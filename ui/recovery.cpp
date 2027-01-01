#include "recovery.h"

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
    QJsonObject contents{{"document", document}, {"origin", origin}};
    if (source != document["source"].toString())
        contents["draft"] = source;
    if (contents == latest)
        return;
    latest = std::move(contents);
    pending = true;
    emit scheduled();
    delay.start(800);
    if (!deadline.isActive())
        deadline.start(5000);
}

static QString writeCopy(const QString &filename, const QJsonObject &contents) {
    QSaveFile file(filename);
    if (!file.open(QIODevice::WriteOnly))
        return file.errorString();
    const auto bytes = QJsonDocument(contents).toJson(QJsonDocument::Compact) + '\n';
    if (!file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner)
        || file.write(bytes) != bytes.size() || !file.commit())
        return file.errorString();
    return {};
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
        const auto error = writeCopy(filename, contents);
        QMetaObject::invokeMethod(this, [this, id, error] {
            if (generation != id)
                return;
            writing = false;
            if (!error.isEmpty())
                return retry(error);
            if (pending)
                flush();
            else
                emit saved();
        }, Qt::QueuedConnection);
    });
}

void Autosave::retry(const QString &reason) {
    pending = true;
    delay.start(10000);
    emit failed(reason);
}

void Autosave::clear() {
    if (latest.isEmpty())
        return;
    delay.stop();
    deadline.stop();
    latest = {};
    pending = false;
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
