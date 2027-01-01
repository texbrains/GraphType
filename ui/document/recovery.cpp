#include "recovery.h"
#include "document_io.h"
#include "diagnostics.h"
#include "source_policy.h"

#include <QDir>
#include <QJsonDocument>
#include <QSaveFile>
#include <QStandardPaths>
#include <QUuid>
#include <utility>

RecoveryFile::RecoveryFile(const QString &filename) : filename(filename), lock(filename + ".lock") {
    // A healthy process may keep a document open for days.
    lock.setStaleLockTime(0);
}

bool RecoveryFile::claim() {
    return lock.tryLock(0);
}

QString RecoveryFile::remove() {
    QFile file(filename);
    if (file.exists() && !file.remove())
        return file.errorString();
    return {};
}

Autosave::Autosave(QString directory) : directory(std::move(directory)) {
    worker.setMaxThreadCount(1);
    for (auto *timer : {&delay, &deadline}) {
        timer->setSingleShot(true);
        connect(timer, &QTimer::timeout, this, &Autosave::flush);
    }
}

Autosave::~Autosave() {
    worker.waitForDone();
}

QString Autosave::defaultDirectory() {
    const auto base = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    return base.isEmpty() ? QString() : QDir(base).filePath("recovery");
}

QList<RecoveryCopy> Autosave::available() const {
    QList<RecoveryCopy> result;
    if (directory.isEmpty())
        return result;
    const auto files = QDir(directory).entryInfoList({"*.autosave"}, QDir::Files | QDir::NoSymLinks, QDir::Time);
    for (const auto &file : files) {
        if (QUuid(file.completeBaseName()).isNull())
            continue;
        auto copy = std::make_shared<RecoveryFile>(file.absoluteFilePath());
        if (copy->claim() && QFile::exists(copy->filename))
            result.append(std::move(copy));
    }
    return result;
}

void Autosave::adopt(RecoveryCopy copy, const QJsonObject &contents) {
    clear();
    active = std::move(copy);
    latest = contents;
}

void Autosave::update(const QJsonObject &document, const QString &source, const QString &origin) {
    const auto confirmed = document.value("source");
    // Check the raw strings before JSON conversion can normalize invalid UTF16.
    if (!confirmed.isString() || !SourcePolicy::losslessInput(confirmed.toString())
        || !SourcePolicy::losslessInput(source) || !QStringView(origin).isValidUtf16()) {
        pending = false;
        delay.stop();
        deadline.stop();
        if (!std::exchange(rejectedInput, true)) {
            Diagnostics::event("autosave.invalid_input", "warning");
            emit failed(tr("The recovery copy contains unsupported text. The last recovery copy, if any, was kept."));
        }
        return;
    }
    const bool wasRejected = std::exchange(rejectedInput, false);
    QJsonObject contents{{"document", document}, {"origin", origin}};
    if (source != document["source"].toString())
        contents["draft"] = source;
    if (contents == latest && !wasRejected)
        return;
    latest = std::move(contents);
    pending = true;
    emit scheduled();
    delay.start(800);
    if (!deadline.isActive())
        deadline.start(5000);
}

namespace {
struct CopyWriteResult {
    QString error;
    bool deterministic = false;
    const char *event = nullptr;
};

CopyWriteResult writeCopy(const QString &filename, const QJsonObject &contents) {
    const auto confirmed = contents.value("document").toObject().value("source");
    const auto draft = contents.value("draft");
    const auto origin = contents.value("origin");
    if (!confirmed.isString() || !SourcePolicy::losslessInput(confirmed.toString())
        || (!draft.isUndefined() && (!draft.isString() || !SourcePolicy::losslessInput(draft.toString())))
        || !origin.isString() || !QStringView(origin.toString()).isValidUtf16())
        return {Autosave::tr("The recovery copy contains unsupported text. The last recovery copy, if any, was kept."),
                true, "autosave.invalid_input"};
    // Serialize once, measure the actual JSON bytes (including escaping and
    // trailing newline), then leave the old durable copy completely untouched
    // if the recovery reader could not accept this envelope.
    auto bytes = QJsonDocument(contents).toJson(QJsonDocument::Compact);
    bytes += '\n';
    if (bytes.size() > DocumentIo::maxRecoveryBytes)
        return {Autosave::tr("The recovery copy exceeds 72 MiB. The last recovery copy, if any, was kept."),
                true, "autosave.too_large"};
    QSaveFile file(filename);
    file.setDirectWriteFallback(false);
    if (!file.open(QIODevice::WriteOnly)
        || !file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner)
        || file.write(bytes) != bytes.size() || !file.commit())
        return {file.errorString()};
    return {};
}
}

void Autosave::flush() {
    if (!pending || writing)
        return;
    delay.stop();
    deadline.stop();
    if (!active) {
        if (directory.isEmpty() || !QDir().mkpath(directory))
            return retry(tr("Cannot create the recovery folder. %1").arg(directory));
        const auto name = QUuid::createUuid().toString(QUuid::WithoutBraces) + ".autosave";
        auto file = std::make_shared<RecoveryFile>(QDir(directory).filePath(name));
        if (!file->claim())
            return retry(tr("Cannot lock the recovery copy. %1").arg(file->filename));
        active = std::move(file);
    }
    pending = false;
    writing = true;
    worker.start([this, filename = active->filename, contents = latest, id = generation] {
        const auto result = writeCopy(filename, contents);
        QMetaObject::invokeMethod(this, [this, id, result] {
            if (generation != id)
                return;
            writing = false;
            // A newer unsupported edit may have arrived while writing an
            // older valid snapshot. Do not hide its error or retry stale data.
            if (rejectedInput)
                return;
            if (result.deterministic) {
                Diagnostics::event(result.event, "warning");
                emit failed(result.error);
                // Retrying the same serialized envelope can never succeed.
                // A newer edit (possibly shrinking the draft) may be pending.
                if (pending)
                    flush();
                return;
            }
            if (!result.error.isEmpty())
                return retry(result.error);
            Diagnostics::event("autosave.succeeded");
            if (pending)
                flush();
            else
                emit saved();
        }, Qt::QueuedConnection);
    });
}

void Autosave::retry(const QString &reason) {
    Diagnostics::event("autosave.failed", "warning");
    pending = true;
    delay.start(10000);
    emit failed(reason);
}

void Autosave::clear() {
    if (latest.isEmpty() && !rejectedInput)
        return;
    delay.stop();
    deadline.stop();
    latest = {};
    pending = false;
    rejectedInput = false;
    // Saving or explicitly discarding must win over any previous queued write.
    ++generation;
    if (writing) {
        worker.waitForDone();
        writing = false;
    }
    if (auto file = std::exchange(active, {})) {
        const auto error = file->remove();
        if (!error.isEmpty())
            emit failed(tr("Could not remove the recovery copy. %1").arg(error));
    }
}
