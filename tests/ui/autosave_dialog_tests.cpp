#include "test_helpers.h"

#include <QAction>
#include <QComboBox>
#include <QDialog>
#include <QDir>
#include <QElapsedTimer>
#include <QLabel>
#include <QMessageBox>
#include <QProcess>
#include <QProcessEnvironment>
#include <QThread>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTimer>
#include <QUuid>

namespace {
void writeBytes(const QString &path, const QByteArray &bytes) {
    QFile file(path);
    check(file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size(),
          "Could not write isolated recovery fixture");
}

QByteArray readBytes(const QString &path) {
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Could not read isolated recovery fixture");
    return file.readAll();
}

QJsonObject drawing(const QString &source) {
    return {{"source", source}, {"objects", QJsonObject{{"A", QJsonObject{{"id", 7}, {"color", "#1256ab"}}}}}};
}

const QString exitInitial = "A=(0,0)";
const QString exitOld = "A=(3,4)";
const QString exitLatest = "A=(5,6)\nB=(";

QStringList exitCopies(const QString &directory) {
    return QDir(directory).entryList({"*.autosave"}, QDir::Files | QDir::Hidden);
}

void checkExitProcess(const QString &mode) {
    QTemporaryDir fixture;
    check(fixture.isValid(), "No isolated Studio exit fixture");
    const auto original = fixture.filePath("original.gtype");
    const auto originalBytes = QJsonDocument(drawing(exitInitial)).toJson();
    writeBytes(original, originalBytes);
    QProcess process;
    auto environment = QProcessEnvironment::systemEnvironment();
    environment.insert("GRAPHTYPE_TEST_EXIT_FIXTURE", fixture.path());
    environment.insert("GRAPHTYPE_TEST_EXIT_MODE", mode);
    process.setProcessEnvironment(environment);
    process.start(QCoreApplication::applicationFilePath(), {"--language", qEnvironmentVariable("GRAPHTYPE_LANGUAGE")});
    const bool finished = process.waitForFinished(20000);
    if (!finished || process.exitStatus() != QProcess::NormalExit || process.exitCode() != 0)
        qWarning().noquote() << process.readAllStandardError();
    check(finished && process.exitStatus() == QProcess::NormalExit && process.exitCode() == 0,
          "Studio exit subprocess did not finish normally");
    const auto files = exitCopies(fixture.path());
    check(readBytes(original) == originalBytes, "Exit recovery overwrote original drawing");
    if (mode == "quit") {
        check(files.size() == 1, "Normal Studio exit did not retain one recovery");
        const auto recovered = QJsonDocument::fromJson(readBytes(fixture.filePath(files.front()))).object();
        check(recovered["document"] == drawing(exitInitial) && recovered["draft"] == exitLatest &&
              recovered["origin"] == QFileInfo(original).absoluteFilePath(),
              "Normal Studio exit lost the newest unapplied draft");
    } else {
        check(files.isEmpty(), "Explicit revert, discard or save was resurrected during quit");
        if (mode == "save")
            check(QJsonDocument::fromJson(readBytes(fixture.filePath("saved.gtype"))).object()["source"] == "A=(5,6)",
                  "Explicit save did not persist latest editable source");
    }
}

bool save(Studio &studio, const QString &path) {
    std::optional<bool> done;
    studio.saveFile(path, [&](bool ok) { done = ok; });
    waitFor([&] { return done.has_value(); }, "Save did not complete");
    return *done;
}
}

// Child executes the actual Studio::start → applicationStateChanged →
// aboutToQuit path in its own application event loop. The parent can inspect
// the orphan after the real window and process have been destroyed.
int autosaveExitChild(const QString &directory, const QString &mode) {
    Studio studio;
    studio.start(directory, QDir(directory).filePath("original.gtype"));
    studio.show();
    auto *source = studio.findChild<QPlainTextEdit *>();
    auto *status = studio.findChild<QLabel *>("recoveryStatus");
    waitFor([&] { return studio.idle() && source->toPlainText() == exitInitial; },
            "Studio exit fixture failed to open");
    QTimer::singleShot(12000, &studio, [] { qFatal("Studio exit fixture timed out"); });
    QTimer::singleShot(0, &studio, [&] {
        source->setPlainText(exitOld);
        // The real application-deactivation connection schedules the write.
        // Emitting the signal avoids relying on a window manager in CI.
        emit qApp->applicationStateChanged(Qt::ApplicationInactive);
        QElapsedTimer barrier;
        barrier.start();
        while (exitCopies(directory).isEmpty() && barrier.elapsed() < 5000)
            QThread::msleep(1);
        check(exitCopies(directory).size() == 1 && status->isHidden(),
              "Studio exit fixture did not capture an unconsumed worker completion");
        source->setPlainText(mode == "save" ? "A=(5,6)" : exitLatest);
        check(studio.isWindowModified(), "Studio exit fixture did not have unsaved edits");
        if (mode == "discard") {
            QTimer::singleShot(0, &studio, [] {
                auto *dialog = qobject_cast<QMessageBox *>(QApplication::activeModalWidget());
                check(dialog, "Explicit discard dialog did not open");
                for (auto *button : dialog->buttons())
                    if (dialog->buttonRole(button) == QMessageBox::DestructiveRole) {
                        button->click();
                        return;
                    }
                qFatal("Explicit discard button missing");
            });
            studio.close();
        } else if (mode == "revert") {
            auto *restore = studio.findChild<QAction *>("restore");
            check(restore && restore->isEnabled(), "Revert unavailable");
            restore->trigger();
            check(source->toPlainText() == exitInitial && !studio.isWindowModified(),
                  "Explicit revert did not return to saved input");
            QCoreApplication::exit(0);
        } else if (mode == "save") {
            studio.saveFile(QDir(directory).filePath("saved.gtype"), [&](bool ok) {
                check(ok && !studio.isWindowModified(), "Explicit save failed");
                QCoreApplication::exit(0);
            });
        } else {
            // An app-level normal exit leaves the latest draft recoverable;
            // a user-initiated close follows the separate discard/save path.
            QCoreApplication::exit(0);
        }
    });
    return QApplication::exec();
}

void checkAutosaveDialog() {
    for (const auto mode : {"quit", "discard", "revert", "save"})
        checkExitProcess(mode);
    QTemporaryDir dir;
    check(dir.isValid(), "No isolated recovery directory");
    const auto original = dir.filePath("original.gtype");
    const auto initial = QJsonDocument(drawing("A=(0,0)")).toJson();
    writeBytes(original, initial);
    const auto recovered = drawing("A=(1,2)");
    const auto draft = QString("A=(1,2)\nB=(");
    const auto good = dir.filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + ".autosave");
    const auto bad = dir.filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + ".autosave");

    Studio studio;
    studio.start(dir.path(), original);
    studio.show();
    auto *source = studio.findChild<QPlainTextEdit *>();
    auto *recover = studio.findChild<QAction *>("recover");
    waitFor([&] { return studio.idle() && source->toPlainText() == "A=(0,0)" && recover->isEnabled(); },
            "Could not open the original before recovery");
    writeBytes(good, QJsonDocument(QJsonObject{{"document", recovered}, {"origin", original}, {"draft", draft}}).toJson());
    writeBytes(bad, "{broken");

    QTimer probe;
    bool checkedBad = false;
    bool checkedGood = false;
    bool switched = false;
    QObject::connect(&probe, &QTimer::timeout, &studio, [&] {
        auto *dialog = studio.findChild<QDialog *>("recoveryDialog");
        if (!dialog || !dialog->isVisible())
            return;
        auto *list = dialog->findChild<QComboBox *>("recoveryList");
        auto *restore = dialog->findChild<QPushButton *>("recoverCopy");
        auto *preview = dialog->findChild<QPlainTextEdit *>("recoverySource");
        if (!list->isEnabled())
            return;
        check(list->count() == 2, "Recovery did not offer both isolated copies");
        if (preview->toPlainText().isEmpty()) {
            check(!restore->isEnabled(), "Corrupt recovery was incorrectly actionable");
            checkedBad = true;
        } else {
            check(preview->toPlainText() == draft && restore->isEnabled(), "Valid recovery preview lost the draft");
            checkedGood = true;
        }
        if (!switched) {
            list->setCurrentIndex(1 - list->currentIndex());
            switched = true;
            return;
        }
        if (checkedGood && checkedBad && !restore->isEnabled()) {
            list->setCurrentIndex(1 - list->currentIndex());
            return;
        }
        if (checkedGood && checkedBad && restore->isEnabled())
            restore->click();
    });
    probe.start(20);
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &studio, [] { qFatal("Recovery dialog timed out"); });
    timeout.start(10000);
    recover->trigger();
    timeout.stop();
    probe.stop();
    waitIdle(studio);
    check(checkedGood && checkedBad && source->toPlainText() == draft && studio.isWindowModified(),
          "Recovered drawing did not preserve unsaved draft and dirty state");
    check(readBytes(original) == initial, "Recovery overwrote the original");
    check(!save(studio, original), "Recovered drawing must not overwrite its origin");
    studio.findChild<QAction *>("restore")->trigger();
    waitIdle(studio);
    check(source->toPlainText() == "A=(1,2)", "Confirmed drawing was not restored");
    auto copy = dir.filePath("recovered.gtype");
    check(save(studio, copy) && !studio.isWindowModified(), "Recovered drawing could not be saved as a new file");
    check(readBytes(original) == initial && !QFile::exists(good) && QFile::exists(bad),
          "Successful save should clear only the adopted recovery copy");
    check(QJsonDocument::fromJson(readBytes(copy)).object()["source"] == "A=(1,2)",
          "Recovered editable document differs from confirmed input");
}
