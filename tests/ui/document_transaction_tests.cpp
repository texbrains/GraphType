#include "test_helpers.h"
#include "document_io.h"
#include "editor/source_editor.h"
#include "recovery.h"

#include <QDialog>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLabel>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTimer>

namespace {
bool fileAction(Studio &studio, void (Studio::*action)(const QString &, Studio::Completion),
                const QString &filename) {
    std::optional<bool> done;
    (studio.*action)(filename, [&](bool ok) { done = ok; });
    waitFor([&] { return done.has_value(); }, "Document file transaction did not finish");
    return *done;
}

QByteArray readFile(const QString &filename) {
    QFile file(filename);
    check(file.open(QIODevice::ReadOnly), "Cannot read test drawing");
    return file.readAll();
}

void writeFile(const QString &filename, const QByteArray &bytes) {
    QFile file(filename);
    check(file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size(), "Cannot write fixture");
}

void edit(Studio &studio, const QString &text) {
    studio.findChild<QPlainTextEdit *>()->setPlainText(text);
}

void checkConcurrentSave(const QString &directory) {
    const auto file = QDir(directory).filePath("shared.gtype");
    const auto copy = QDir(directory).filePath("copy.gtype");
    Studio a, b;
    waitIdle(a);
    waitIdle(b);
    edit(a, "A=(0,0)");
    check(fileAction(a, &Studio::saveFile, file), "Initial drawing save failed");
    check(fileAction(b, &Studio::openFile, file), "Second window could not open shared drawing");
    edit(a, "A=(1,2)");
    check(fileAction(a, &Studio::saveFile, file), "First window save failed");
    const auto first = readFile(file);
    auto *bSource = b.findChild<QPlainTextEdit *>();
    edit(b, "A=(3,4)");
    check(!fileAction(b, &Studio::saveFile, file), "Stale window silently overwrote newer drawing");
    check(readFile(file) == first && bSource->toPlainText() == "A=(3,4)" && b.isWindowModified(),
          "Conflict changed the newer disk drawing or lost the stale window's draft");
    check(fileAction(b, &Studio::saveFile, copy), "Could not save the conflicted drawing as a new file");
    check(readFile(file) == first && !b.isWindowModified(), "Save As altered the original drawing");
    // New destination names are not implicit overwrite consent.
    edit(b, "A=(5,6)");
    check(!fileAction(b, &Studio::saveFile, file) && readFile(file) == first,
          "Programmatic Save As replaced an unrelated existing drawing");

    // Same byte count and mtime are not an adequate external-change detector.
    auto external = first;
    external.replace("A=(1,2)", "A=(9,8)");
    check(external.size() == first.size() && external != first, "Invalid equal-size conflict fixture");
    const auto previousTime = QFileInfo(file).lastModified();
    writeFile(file, external);
    {
        QFile changed(file);
        check(changed.open(QIODevice::ReadWrite), "Cannot open changed fixture");
        check(changed.setFileTime(previousTime, QFileDevice::FileModificationTime), "Cannot restore fixture mtime");
    }
    edit(a, "A=(7,6)");
    check(!fileAction(a, &Studio::saveFile, file) && readFile(file) == external
              && a.findChild<QPlainTextEdit *>()->toPlainText() == "A=(7,6)" && a.isWindowModified(),
          "Equal-size external write was not detected by exact fingerprint");

    // A deleted original is also a conflict, not implicit permission to recreate it.
    check(QFile::remove(file), "Cannot remove isolated shared drawing");
    check(!fileAction(a, &Studio::saveFile, file) && !QFileInfo::exists(file),
          "Stale document silently recreated an externally deleted file");

    // Invalid drafts remain untouched if file conflict or locking rejects save.
    const auto savedCopy = readFile(copy);
    edit(b, "A=(");
    QLockFile lock(DocumentIo::canonicalTarget(copy) + ".graphtype-save.lock");
    check(lock.tryLock(0), "Could not claim fixture write lock");
    check(!fileAction(b, &Studio::saveFile, copy), "Window saved through an occupied lock");
    lock.unlock();
    check(bSource->toPlainText() == "A=(" && readFile(copy) == savedCopy,
          "Lock conflict lost an invalid draft or changed the file");
    check(!fileAction(b, &Studio::saveFile, copy) && bSource->toPlainText() == "A=("
              && readFile(copy) == savedCopy, "Invalid draft disappeared during save");
}

void checkNativeBudget(const QString &directory) {
    const auto file = QDir(directory).filePath("boundary.gtype");
    QByteArray bytes = "{}";
    bytes.append(QByteArray(DocumentIo::maxNativeBytes - bytes.size(), ' '));
    {
        DocumentIo::NativeWrite first(file);
        check(bool(first.prepare()), "Cannot prepare native boundary fixture");
        check(bool(first.commit(bytes)), "Exact native byte limit should be writable");
    }
    QByteArray read;
    DocumentIo::Stamp stamp;
    check(bool(DocumentIo::readBytes(file, DocumentIo::maxNativeBytes, read, &stamp)) && read == bytes,
          "Exact native byte limit should be readable");
    {
        DocumentIo::NativeWrite next(file);
        check(bool(next.prepare()) && DocumentIo::sameStamp(stamp, next.before()),
              "Native read fingerprint differs from the previously read raw bytes");
        DocumentIo::NativeWrite contender(file);
        check(contender.prepare().failure == DocumentIo::Failure::Locked,
              "Two write transactions acquired the same target lock");
        bytes += ' ';
        check(next.commit(bytes).failure == DocumentIo::Failure::TooLarge,
              "Native writer accepted a drawing the reader cannot open");
    }
    QByteArray unchanged;
    check(bool(DocumentIo::readBytes(file, DocumentIo::maxNativeBytes, unchanged)) && unchanged == read,
          "Rejected oversized native save replaced the previous durable copy");
    // Revalidate after preparation: a non-cooperating writer can ignore the lock.
    const auto tiny = QDir(directory).filePath("external.gtype");
    writeFile(tiny, "{}");
    DocumentIo::NativeWrite transaction(tiny);
    check(bool(transaction.prepare()), "Cannot prepare non-cooperating modification fixture");
    writeFile(tiny, "{ }");
    check(transaction.commit("{\"new\":true}").failure == DocumentIo::Failure::Changed
              && readFile(tiny) == "{ }", "Native commit did not recheck external changes");
}

void checkLargeRecovery(const QString &directory) {
    const auto folder = QDir(directory).filePath("large-recovery");
    const QJsonObject doc{{"source", "A=(0,0)"}, {"objects", QJsonObject{{"A", QJsonObject{{"id", 1}, {"color", "#3565ed"}}}}}};
    const auto original = QDir(directory).filePath("recovery-original.gtype");
    const auto originalBytes = QJsonDocument(doc).toJson();
    writeFile(original, originalBytes);
    // Backslashes expand to two bytes each in JSON. Keep lines bounded enough
    // for the editor to handle the entire invalid draft on actual recovery.
    const auto draft = (QString(4095, QLatin1Char('\\')) + '\n').repeated(4352);
    QString filename;
    {
        Autosave writer(folder);
        int saves = 0;
        QObject::connect(&writer, &Autosave::saved, [&] { ++saves; });
        // This was rejected by the old recovery reader even though autosave
        // reported success. Use an invalid draft, not a giant accepted scene.
        writer.update(doc, draft, original);
        writer.flush();
        waitFor([&] { return saves == 1; }, "Large recovery copy did not save");
        const auto files = QDir(folder).entryList({"*.autosave"}, QDir::Files | QDir::Hidden);
        check(files.size() == 1, "Missing large recovery copy");
        filename = QDir(folder).filePath(files.first());
    }
    check(QFileInfo(filename).size() > DocumentIo::maxNativeBytes, "Recovery regression did not exceed old budget");
    Studio receiver;
    QTimer probe;
    bool ready = false;
    QObject::connect(&probe, &QTimer::timeout, &receiver, [&] {
        auto *dialog = receiver.findChild<QDialog *>("recoveryDialog");
        if (!dialog || !dialog->isVisible())
            return;
        auto *restore = dialog->findChild<QPushButton *>("recoverCopy");
        if (!restore || !restore->isEnabled())
            return;
        auto *text = dialog->findChild<QPlainTextEdit *>("recoverySource");
        check(text && text->toPlainText().size() == 64 * 1024,
              "Large source preview should be bounded without truncating recovery data");
        ready = true;
        probe.stop();
        dialog->accept();
    });
    // Guard against a regression leaving the modal dialog active forever.
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &receiver, [] {
        qFatal("Recovery UI did not accept the oversized escaped draft");
    });
    probe.start(20);
    timeout.start(10000);
    receiver.start(folder);
    waitFor([&] { return ready && receiver.idle(); }, "Large recovery preview was not usable or recovery did not complete");
    timeout.stop();
    probe.stop();
    const auto envelope = QJsonDocument::fromJson(readFile(filename)).object();
    check(envelope["draft"].toString() == draft, "Preview truncated the actual recovery data");
    const auto *source = receiver.findChild<SourceEditor *>();
    check(source && source->sourceText() == draft && receiver.isWindowModified(),
          "Actual Recover did not retain the entire escaped invalid draft");
    check(readFile(original) == originalBytes, "Actual recovery changed the original drawing");
}
}

void checkDocumentTransactions() {
    QTemporaryDir directory;
    check(directory.isValid(), "Missing document transaction fixture folder");
    checkConcurrentSave(directory.path());
    checkNativeBudget(directory.path());
    checkLargeRecovery(directory.path());
}
