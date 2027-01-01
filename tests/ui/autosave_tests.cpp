#include "recovery.h"
#include "document_io.h"

#include <QCoreApplication>
#include <QDir>
#include <QEventLoop>
#include <QElapsedTimer>
#include <QThread>
#include <QFile>
#include <QJsonDocument>
#include <QProcess>
#include <QTemporaryDir>

#include <iostream>
#include <utility>

namespace {
void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}

void waitFor(auto ready, const char *message) {
    if (ready())
        return;
    QEventLoop loop;
    QTimer poll;
    QObject::connect(&poll, &QTimer::timeout, [&] {
        if (ready())
            loop.quit();
    });
    poll.start(10);
    QTimer::singleShot(9000, &loop, &QEventLoop::quit);
    loop.exec();
    check(ready(), message);
}

const QString source = "A=(1,2) # 顶点";
const QString draft = source + "\nB=(";
const QJsonObject document{{"source", source},
                           {"objects", QJsonObject{{"A", QJsonObject{{"id", 7}, {"color", "#1256ab"}}}}}};

QJsonObject read(const QString &path) {
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Cannot read recovery file");
    const auto bytes = file.readAll();
    check(bytes.isValidUtf8(), "Invalid UTF-8 in recovery file");
    return QJsonDocument::fromJson(bytes).object();
}

QStringList copies(const QString &directory) {
    return QDir(directory).entryList({"*.autosave"}, QDir::Files | QDir::Hidden);
}

int child(const QString &directory, const QString &origin) {
    Autosave window(directory);
    QObject::connect(&window, &Autosave::saved, [] { std::cout << "saved" << std::endl; });
    QTimer::singleShot(20000, QCoreApplication::instance(), &QCoreApplication::quit);
    window.update(document, draft, origin);
    window.flush();
    return QCoreApplication::exec();
}

int normalExitChild(const QString &directory) {
    Autosave window(directory);
    int writes = 0;
    QObject::connect(&window, &Autosave::saved, [&] { ++writes; });
    QObject::connect(QCoreApplication::instance(), &QCoreApplication::aboutToQuit,
                     &window, &Autosave::flushForExit);
    QTimer::singleShot(0, &window, [&] {
        window.update(document, draft + " old", {});
        window.flush();
        // Keep the GUI callback on the stack until the worker has committed.
        // The result callback is queued, so it provably cannot have executed.
        QElapsedTimer barrier;
        barrier.start();
        while (copies(directory).isEmpty() && barrier.elapsed() < 5000)
            QThread::msleep(1);
        check(copies(directory).size() == 1 && writes == 0,
              "Normal exit test failed to create an unconsumed write completion");
        window.update(document, draft + " newest", {});
        QCoreApplication::quit();
    });
    return QCoreApplication::exec();
}

void checkNormalExit(const QString &directory) {
    QTemporaryDir childDirectory(QDir(directory).filePath("exit-XXXXXX"));
    check(childDirectory.isValid(), "Cannot isolate the normal-exit copy");
    QProcess process;
    process.start(QCoreApplication::applicationFilePath(), {"--normal-exit", childDirectory.path()});
    check(process.waitForFinished(10000) && process.exitStatus() == QProcess::NormalExit &&
          process.exitCode() == 0, "Autosave normal-exit subprocess did not finish");
    const auto files = copies(childDirectory.path());
    check(files.size() == 1, "Normal exit should leave one recovery copy");
    const auto contents = read(QDir(childDirectory.path()).filePath(files.front()));
    check(contents["document"] == document && contents["draft"] == draft + " newest" &&
          contents["origin"] == "", "Normal exit lost the latest queued draft");
}

void checkCrash(const QString &directory) {
    const auto origin = QDir(directory).filePath("三角形.gtype");
    QProcess process;
    process.start(QCoreApplication::applicationFilePath(), {"--child", directory, origin});
    check(process.waitForReadyRead(10000) && process.readLine().trimmed() == "saved",
          "The child did not commit its recovery file");

    // Two windows editing the same path must never replace or offer each other's live work.
    Autosave live(directory), recovery(directory);
    live.update(document, source, origin);
    live.flush();
    waitFor([&] { return copies(directory).size() == 2; }, "Each window needs a separate copy");
    check(recovery.available().isEmpty(), "A running window was offered for recovery");
    process.kill();
    check(process.waitForFinished(5000), "Failed to terminate the child");
    auto candidates = recovery.available();
    check(candidates.size() == 1 && live.available().isEmpty(), "Preview must exclusively claim the orphan");
    const auto path = candidates.front()->filename;
    const auto contents = read(path);
    check(contents["document"] == document && contents["draft"] == draft && contents["origin"] == origin,
          "The crashed window lost its confirmed input, separate draft or original path");

    int writes = 0;
    QObject::connect(&recovery, &Autosave::saved, [&] { ++writes; });
    recovery.adopt(std::move(candidates.front()), contents);
    recovery.update(document, "", origin);
    recovery.flush();
    waitFor([&] { return writes == 1; }, "The recovered window did not update the adopted copy");
    check(read(path)["draft"] == "" && copies(directory).size() == 2 && live.available().isEmpty(),
          "Erasing all draft text must preserve an explicit empty draft in the claimed copy");
    recovery.clear();
    check(!QFile::exists(path) && copies(directory).size() == 1, "Discard removed the wrong window's copy");
    live.clear();
}

void checkScheduling(const QString &directory) {
    Autosave window(directory);
    int writes = 0;
    QObject::connect(&window, &Autosave::saved, [&] { ++writes; });
    for (int i = 0; i < 30; ++i)
        window.update(document, draft + QString::number(i), {});
    window.update(document, source, {});
    waitFor([&] { return writes > 0; }, "Idle edits never reached disk");
    const auto files = copies(directory);
    check(files.size() == 1 && writes == 1, "An edit burst should produce one recovery copy");
    const auto contents = read(QDir(directory).filePath(files.front()));
    check(contents["document"] == document && contents["origin"] == "" && !contents.contains("draft"),
          "An untitled drawing retained an earlier draft after reverting to confirmed text");

    QTimer typing;
    int edits = 0;
    QObject::connect(&typing, &QTimer::timeout, [&] {
        window.update(document, draft + QString::number(++edits), {});
    });
    typing.start(120);
    waitFor([&] { return writes > 1; }, "Continuous typing starved the recovery deadline");
    typing.stop();
    check(edits > 1 && read(QDir(directory).filePath(files.front()))["draft"].toString().startsWith(draft),
          "The deadline must persist an in-progress draft");
    window.clear();
}

void checkFailureAndClear(const QString &directory) {
    const auto blocked = QDir(directory).filePath("blocked");
    QFile barrier(blocked);
    check(barrier.open(QIODevice::WriteOnly), "Cannot create the conflicting file");
    barrier.close();
    Autosave window(blocked);
    QString failure;
    int writes = 0;
    QObject::connect(&window, &Autosave::failed, [&](const QString &reason) { failure = reason; });
    QObject::connect(&window, &Autosave::saved, [&] { ++writes; });
    window.update(document, draft, {});
    window.flush();
    waitFor([&] { return !failure.isEmpty(); }, "An unwritable directory needs a diagnostic");
    check(writes == 0 && barrier.remove(), "An unsuccessful write was reported as saved");
    window.flush();
    waitFor([&] { return writes == 1; }, "Retry did not preserve the pending changes");
    const auto first = copies(blocked);
    check(first.size() == 1 && read(QDir(blocked).filePath(first.front()))["draft"] == draft,
          "The retry lost the unsaved draft");

    window.update(document, draft + QString(256 * 1024, 'x'), {});
    window.flush();
    window.clear();
    QCoreApplication::processEvents();
    check(copies(blocked).isEmpty() && writes == 1, "An interrupted write revived a discarded drawing");
    // A second edit can arrive before the first completion reaches the event loop.
    window.update(document, draft, {});
    window.flush();
    window.update(document, source, {});
    waitFor([&] { return writes == 2; }, "A fresh document could not be autosaved after discard");
    const auto files = copies(blocked);
    check(files.size() == 1 && !read(QDir(blocked).filePath(files.front())).contains("draft"),
          "An earlier asynchronous write overwrote the new document");
    window.clear();
}
void checkExitDrain(const QString &directory) {
    QTemporaryDir childDirectory(QDir(directory).filePath("drain-XXXXXX"));
    check(childDirectory.isValid(), "Cannot isolate the shutdown drain");
    const auto folder = childDirectory.path();
    // A never-flushed edit is also preserved when the owner is destroyed
    // without a running event loop (not an explicit user discard).
    {
        Autosave window(folder);
        window.update(document, draft, {});
    }
    auto files = copies(folder);
    check(files.size() == 1, "Destructor did not drain a pending recovery");
    const auto path = QDir(folder).filePath(files.front());
    const auto original = read(path);
    check(original["draft"] == draft, "Destructor lost a pending draft");

    Autosave window(folder);
    const auto candidates = window.available();
    check(candidates.size() == 1, "Could not adopt exit fixture");
    window.adopt(candidates.front(), original);
    // New valid write in flight, then newest invalid or oversized envelope.
    // Neither rejection is allowed to overwrite the preceding valid snapshot.
    window.update(document, draft + " valid", {});
    window.flush();
    window.update(document, draft + QChar(0x2029), {});
    window.flushForExit();
    check(read(path)["draft"] == draft + " valid", "Invalid shutdown draft damaged the preceding valid snapshot");
    QCoreApplication::processEvents(); // stale notification must be harmless
    window.update(document, draft + " newer", {});
    window.flush();
    window.update(document, QString(DocumentIo::maxRecoveryBytes / 2 + 1, '"'), {});
    window.flushForExit();
    check(read(path)["draft"] == draft + " newer", "Oversized shutdown envelope damaged the valid snapshot");
    QCoreApplication::processEvents();

    // An explicit discard wins over both current and pending writes.
    window.update(document, draft + " first", {});
    window.flush();
    window.update(document, draft + " second", {});
    window.clear();
    window.flushForExit();
    QCoreApplication::processEvents();
    check(copies(folder).isEmpty(), "Quit drain resurrected a deliberately discarded copy");
}

void checkSizeBudget(const QString &directory) {
    Autosave window(directory);
    int saves = 0, failures = 0;
    QObject::connect(&window, &Autosave::saved, [&] { ++saves; });
    QObject::connect(&window, &Autosave::failed, [&](const QString &) { ++failures; });
    window.update(document, draft, {});
    window.flush();
    waitFor([&] { return saves == 1; }, "Initial small recovery did not save");
    const auto first = copies(directory);
    check(first.size() == 1, "Unexpected initial recovery copies");
    const auto path = QDir(directory).filePath(first.front());
    const auto original = read(path);

    // The budget is serialized JSON bytes, not QString characters. Escaped
    // quotes expand to twice their source size and exceed the recovery budget.
    const QString oversized(DocumentIo::maxRecoveryBytes / 2 + 1, '"');
    window.update(document, oversized, {});
    window.flush();
    waitFor([&] { return failures == 1; }, "Oversized recovery did not report an error");
    check(saves == 1 && copies(directory) == first && read(path) == original,
          "Oversized recovery replaced the last valid copy or reported success");
    window.flush();
    QCoreApplication::processEvents();
    check(failures == 1, "A deterministic oversized envelope was immediately retried");

    window.update(document, draft + QChar(0x2029), {});
    check(failures == 2 && saves == 1 && read(path) == original,
          "Unsupported source character was accepted by the recovery writer");
    window.flush();
    check(failures == 2, "Unsupported draft was retried without a new edit");

    // A subsequent edit that reduces the draft below the budget must resume recovery.
    window.update(document, draft + "1", {});
    window.flush();
    waitFor([&] { return saves == 2; }, "Smaller draft did not resume autosave");
    check(read(path)["draft"] == draft + "1", "Resumed autosave lost the newer draft");
    const auto valid = read(path);
    window.update(document, draft + "2", QString(QChar(0xd800)));
    check(failures == 3 && read(path) == valid, "Invalid UTF16 origin replaced the durable copy");
    window.update(document, draft + "2", {});
    window.flush();
    waitFor([&] { return saves == 3; }, "Valid origin did not resume autosave");
    auto invalid = document;
    invalid["source"] = QString("A=(0,0)") + QChar(0x2028);
    window.update(invalid, draft, {});
    check(failures == 4 && read(path)["draft"] == draft + "2",
          "Unsupported confirmed source replaced the durable copy");
    window.clear();
}
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    const auto args = app.arguments();
    if (args.size() == 4 && args.at(1) == "--child")
        return child(args.at(2), args.at(3));
    if (args.size() == 3 && args.at(1) == "--normal-exit")
        return normalExitChild(args.at(2));
    QTemporaryDir folder;
    check(folder.isValid(), "No temporary recovery directory");
    checkNormalExit(folder.path());
    checkCrash(folder.path());
    checkScheduling(folder.path());
    checkFailureAndClear(folder.path());
    checkSizeBudget(folder.path());
    checkExitDrain(folder.path());
    qInfo("GraphType autosave and recovery passed");
}
