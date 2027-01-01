#include "diagnostics.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <QJsonObject>
#include <QTemporaryDir>
#include <QThread>

namespace {
void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    QTemporaryDir logs;
    check(logs.isValid(), "Missing test directory");
    Diagnostics::start(logs.path(), 2048);
    const auto session = Diagnostics::newSession();
    check(Diagnostics::newSession() != session, "Session IDs must be unique within a process");
    // Multiple rotations, including queue pressure; no document data is accepted.
    for (int i = 0; i < 400; ++i)
        Diagnostics::event("test.rotation", "info", session, 2, i + 1, 3, 5, 7);
    Diagnostics::stop();
    const QDir dir(logs.path());
    const auto files = dir.entryInfoList({"events-*.jsonl"}, QDir::Files);
    check(files.size() == 5, "Expected bounded rotation");
    for (const auto &file : files)
        check(file.size() <= 2048, "Log file exceeded its byte limit");
    QByteArray bundle;
    check(Diagnostics::bundle(bundle) && !bundle.isEmpty(), "Could not collect persisted logs");
    const auto lines = bundle.split('\n');
    bool sawEvent = false;
    for (const auto &line : lines) {
        if (line.isEmpty())
            continue;
        const auto row = QJsonDocument::fromJson(line).object();
        check(row["event"].isString() && row["time"].isString(), "Malformed diagnostic record");
        check(!row.contains("source") && !row.contains("filename") && !row.contains("error"),
              "Sensitive fields must not be emitted");
        if (row["event"] == "test.rotation") {
            check(row["session"].toInteger() == qint64(session) && row["generation"].toInteger() == 2 &&
                  row["revision"].toInteger() == 3 && row["objectId"].toInteger() == 5 &&
                  row["line"].toInteger() == 7, "Missing numeric context");
            sawEvent = true;
        }
    }
    check(sawEvent, "No event was persisted");
    // An unrelated existing file under a reserved log name is never appended to.
    QTemporaryDir alienDir;
    check(alienDir.isValid(), "Missing second temporary directory");
    QFile alien(alienDir.filePath("events-0.jsonl"));
    check(alien.open(QIODevice::WriteOnly) && alien.write("{\"source\":\"private\"}") > 0,
          "Cannot create an unrelated file");
    alien.close();
    Diagnostics::start(alienDir.path());
    Diagnostics::event("test.unsafe_file");
    Diagnostics::stop();
    check(alien.open(QIODevice::ReadOnly) && alien.readAll() == "{\"source\":\"private\"}",
          "Logging changed an unrelated file");
    check(!Diagnostics::bundle(bundle), "Unrelated data entered a support bundle");
    // A file in place of the directory simulates a fast, deterministic IO failure.
    const auto blocked = dir.filePath("not-a-directory");
    QFile file(blocked);
    check(file.open(QIODevice::WriteOnly) && file.write("keep") == 4, "Cannot create IO blocker");
    file.close();
    Diagnostics::start(blocked);
    Diagnostics::event("test.unwritable");
    Diagnostics::stop();
    check(file.open(QIODevice::ReadOnly) && file.readAll() == "keep", "IO failure changed blocker");
    check(!Diagnostics::bundle(bundle), "Unexpected bundle from unwritable store");
}
