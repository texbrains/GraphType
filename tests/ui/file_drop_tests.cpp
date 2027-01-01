#include "test_helpers.h"

#include <QAction>
#include <QDragEnterEvent>
#include <QDropEvent>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QJsonDocument>
#include <QLabel>
#include <QMessageBox>
#include <QMimeData>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTimer>
#include <QTabWidget>
#include <QSet>
#include <QUrl>

namespace {
QByteArray bytes(const QString &file) {
    QFile input(file);
    check(input.open(QIODevice::ReadOnly), "Cannot read drawing fixture");
    return input.readAll();
}

void fixture(const QString &file, const QJsonObject &document) {
    QFile output(file);
    check(output.open(QIODevice::WriteOnly), "Cannot create drawing fixture");
    const auto data = QJsonDocument(document).toJson();
    check(output.write(data) == data.size(), "Cannot write drawing fixture");
}

void drop(QWidget *target, const QList<QUrl> &urls, bool allowed = true) {
    QMimeData mime;
    mime.setUrls(urls);
    QDragEnterEvent enter(QPointF(20, 20), Qt::CopyAction | Qt::MoveAction, &mime,
                          Qt::LeftButton, Qt::NoModifier);
    QApplication::sendEvent(target, &enter);
    check(enter.isAccepted() == allowed, "File drag enter was incorrectly accepted/rejected");
    if (!allowed)
        return;
    QDropEvent event(QPointF(20, 20), Qt::CopyAction | Qt::MoveAction, &mime,
                     Qt::LeftButton, Qt::NoModifier);
    QApplication::sendEvent(target, &event);
    check(event.isAccepted() && event.dropAction() == Qt::CopyAction,
          "Native file drop must accept only copy");
}
}

void checkFileDrop() {
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create file drop test directory");
    const auto targetFile = folder.filePath("target drawing.gtype");
    const auto donorFile = folder.filePath("导入 drawing.GTYPE");
    const auto badFile = folder.filePath("invalid.gtype");
    Session fixtureEngine;
    const QString targetSource = "# Current drawing\nA=(20,10)\nB=(24,10)\ns=segment(A,B)";
    const QString donorSource = "# Donor drawing\nA=(0,0)\nB=(4,0)\ns=segment(A,B)\nM=midpoint(A,B)\nt=text(M,\"A and B\")";
    check(request(fixtureEngine, {{"op", "new"}, {"source", targetSource}})["ok"].toBool(),
          "Cannot create target model");
    fixture(targetFile, fixtureEngine.document());
    check(request(fixtureEngine, {{"op", "new"}, {"source", donorSource}})["ok"].toBool(),
          "Cannot create donor model");
    check(request(fixtureEngine, {{"op", "style"}, {"name", "s"}, {"color", "#2255CC"}, {"width", 3.}})["ok"].toBool(),
          "Cannot style donor segment");
    const auto donor = fixtureEngine.document();
    fixture(donorFile, donor);
    fixture(badFile, QJsonObject{{"source", "X=segment(No,Points)"}, {"objects", QJsonObject{}}});
    const auto originalTarget = bytes(targetFile);
    const auto originalDonor = bytes(donorFile);

    Studio studio;
    studio.resize(1200, 800);
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *objects = studio.findChild<QTreeWidget *>("objectTree");
    check(editor && canvas && objects, "Missing workspace components");
    const auto undo = studio.findChild<QAction *>("undo");
    const auto redo = studio.findChild<QAction *>("redo");
    const auto appendAction = studio.findChild<QAction *>("appendDrawing");
    check(undo && redo && appendAction, "Missing drawing history or append action");

    // The save dialog uses the same localized untitled name as the window.
    bool sawSave = false;
    QTimer saveDriver;
    saveDriver.setInterval(10);
    QObject::connect(&saveDriver, &QTimer::timeout, &studio, [&] {
        auto *dialog = qobject_cast<QFileDialog *>(QApplication::activeModalWidget());
        if (!dialog)
            return;
        const auto expected = qgetenv("GRAPHTYPE_LANGUAGE") == "zh_CN"
            ? QStringLiteral("未命名.gtype") : QStringLiteral("Untitled.gtype");
        check(QFileInfo(dialog->selectedFiles().value(0)).fileName() == expected,
              "Save dialog did not suggest the localized untitled file name");
        sawSave = true;
        dialog->reject();
    });
    saveDriver.start();
    studio.findChild<QAction *>("save")->trigger();
    waitIdle(studio);
    saveDriver.stop();
    check(sawSave && !studio.isWindowModified(), "Cancelling initial save changed the blank document");

    // Empty unsaved canvas opens directly, including a file with whitespace.
    drop(canvas, {QUrl::fromLocalFile(targetFile)});
    waitFor([&] { return editor->toPlainText() == targetSource && studio.idle(); }, "Blank canvas did not load dropped file");
    check(studio.windowTitle().contains(QFileInfo(targetFile).fileName())
              && !studio.isWindowModified() && objectCount(objects) == 3,
          "Direct file drop did not open as a saved independent drawing");

    QStringList newWindows;
    QObject::connect(&studio, &Studio::openInNewWindowRequested, &studio,
                     [&](const QString &file) { newWindows.append(file); });

    auto choose = [&](QWidget *where, const QList<QUrl> &urls, const QString &button,
                      bool disabled = false, std::optional<QMessageBox::ButtonRole> confirmation = {}) {
        bool sawChoice = false, sawConfirmation = false;
        QTimer driver;
        driver.setInterval(10);
        QObject::connect(&driver, &QTimer::timeout, &studio, [&] {
            auto *modal = qobject_cast<QMessageBox *>(QApplication::activeModalWidget());
            if (!modal)
                return;
            if (modal->objectName() == "dropDrawingDialog") {
                if (sawChoice)
                    return;
                sawChoice = true;
                auto *action = modal->findChild<QPushButton *>(button);
                check(action, "Missing requested file drop option");
                check(action->isEnabled() != disabled, "Unexpected file drop option state");
                if (disabled)
                    modal->findChild<QPushButton *>("dropCancel")->click();
                else
                    action->click();
            } else if (confirmation && !sawConfirmation) {
                sawConfirmation = true;
                for (auto *action : modal->buttons()) {
                    if (modal->buttonRole(action) == *confirmation) {
                        action->click();
                        return;
                    }
                }
                check(false, "Missing unsaved drawing confirmation action");
            }
        });
        QTimer timeout;
        timeout.setSingleShot(true);
        QObject::connect(&timeout, &QTimer::timeout, &studio, [] {
            qFatal("File drop workflow timed out");
        });
        driver.start();
        timeout.start(5000);
        drop(where, urls);
        waitFor([&] { return sawChoice && studio.idle() && (!confirmation || sawConfirmation); },
                "File drop mode did not complete");
        driver.stop();
        timeout.stop();
    };

    // Open separately: no replacement, no undo entry, exact Unicode path.
    choose(canvas, {QUrl::fromLocalFile(donorFile)}, "dropNewWindow");
    check(newWindows == QStringList{QFileInfo(donorFile).absoluteFilePath()}
              && editor->toPlainText() == targetSource && !studio.isWindowModified(),
          "Open in new window changed the current drawing");

    studio.findChild<QTabWidget *>()->setCurrentIndex(1);
    // An actual drag over the source editor must append objects, never insert a URI.
    choose(editor->viewport(), {QUrl::fromLocalFile(donorFile)}, "dropAppend");
    const auto merged = editor->toPlainText();
    check(merged.startsWith(targetSource) && merged.contains("# Donor drawing")
              && merged.contains("A_2=(0,0)") && merged.contains("B_2=(4,0)")
              && merged.contains("s_2=segment(A_2,B_2)") && merged.contains("M=midpoint(A_2,B_2)")
              && merged.contains("A and B") && objectCount(objects) == 8,
          "Native append did not remap the editable source or preserve comments");
    check(studio.windowTitle().contains(QFileInfo(targetFile).fileName()) && studio.isWindowModified(),
          "Append changed the target path or did not mark it modified");
    QSet<qint64> identities;
    for (QTreeWidgetItemIterator it(objects); *it; ++it) {
        const auto id = (*it)->data(0, Qt::UserRole).toLongLong();
        if (id) {
            check(!identities.contains(id), "Imported object identity collision");
            identities.insert(id);
        }
    }
    check(identities.size() == 8, "Missing appended identities");
    check(undo->isEnabled(), "Append did not create a history entry");
    undo->trigger();
    waitIdle(studio);
    check(editor->toPlainText() == targetSource && objectCount(objects) == 3 && !studio.isWindowModified(),
          "Single append undo did not restore the exact saved target");
    redo->trigger();
    waitIdle(studio);
    check(editor->toPlainText() == merged && objectCount(objects) == 8, "Append redo failed");
    undo->trigger();
    waitIdle(studio);

    // Invalid input must not change the target or create history.
    choose(canvas, {QUrl::fromLocalFile(badFile)}, "dropAppend");
    check(editor->toPlainText() == targetSource && objectCount(objects) == 3 && !studio.isWindowModified(),
          "Rejected donor partially modified the current document");

    // File URI drops must not become source text; don't silently apply or discard drafts.
    const auto draft = targetSource + "\ninvalid draft";
    editor->setPlainText(draft);
    check(!appendAction->isEnabled() && studio.isWindowModified(), "Append command should protect source draft");
    choose(editor->viewport(), {QUrl::fromLocalFile(donorFile)}, "dropAppend", true);
    check(editor->toPlainText() == draft, "Draft changed after rejected append");
    drop(editor->viewport(), {QUrl("https://example.invalid/not-a-local.gtype")}, false);
    check(editor->toPlainText() == draft, "Remote URL became source text");
    choose(editor->viewport(), {QUrl::fromLocalFile(donorFile)}, "dropReplace", false, QMessageBox::RejectRole);
    check(editor->toPlainText() == draft && studio.isWindowModified(),
          "Cancelled replacement lost source draft");
    choose(editor->viewport(), {QUrl::fromLocalFile(donorFile)}, "dropReplace", false, QMessageBox::DestructiveRole);
    check(editor->toPlainText() == donorSource && objectCount(objects) == 5 && !studio.isWindowModified()
              && studio.windowTitle().contains(QFileInfo(donorFile).fileName()),
          "Confirmed replacement did not load the donor");
    check(!undo->isEnabled(), "Replacement carried old document history");

    choose(canvas, {QUrl::fromLocalFile(targetFile), QUrl::fromLocalFile(donorFile)}, "dropNewWindow");
    check(newWindows.size() == 3 && newWindows.at(1) == QFileInfo(targetFile).absoluteFilePath()
              && newWindows.at(2) == QFileInfo(donorFile).absoluteFilePath()
              && editor->toPlainText() == donorSource, "Multiple files did not open as independent drawings");
    check(bytes(targetFile) == originalTarget && bytes(donorFile) == originalDonor,
          "Native file drop modified input files");

    // Capacity is a property of the native document, not of a particular
    // view. Exercise actual desktop save, append, draft rejection and history.
    {
        const auto largeFile = folder.filePath("capacity-1024.gtype");
        const auto savedFile = folder.filePath("capacity-2048.gtype");
        QString largeSource;
        QJsonObject items;
        for (int i = 0; i < 1024; ++i) {
            const auto name = QString("P%1").arg(i);
            largeSource += QString("%1=(%2,%3)\n").arg(name).arg(i % 32).arg(i / 32);
            items.insert(name, QJsonObject{{"id", i + 1}, {"color", "#252d41"}, {"labelHidden", true}});
        }
        fixture(largeFile, QJsonObject{{"source", largeSource}, {"objects", items}});
        Studio larger;
        larger.resize(1200, 800);
        larger.show();
        waitIdle(larger);
        auto *largeEditor = larger.findChild<QPlainTextEdit *>();
        auto *largeTree = larger.findChild<QTreeWidget *>("objectTree");
        auto *largeCanvas = larger.findChild<Canvas *>();
        auto perform = [&](auto method, const QString &file) {
            std::optional<bool> result;
            (larger.*method)(file, [&](bool ok) { result = ok; });
            waitFor([&] { return result.has_value() && larger.idle(); }, "Capacity operation timed out");
            return *result;
        };
        check(perform(&Studio::openFile, largeFile) && objectCount(largeTree) == 1024,
              "Desktop could not open expanded native document");
        check(perform(&Studio::appendFile, largeFile) && objectCount(largeTree) == 2048,
              "Desktop could not append to the expanded capacity");
        const auto largeMerged = largeEditor->toPlainText();
        check(largeMerged.contains("P0_2="), "Expanded append did not remap duplicate names");
        check(!perform(&Studio::appendFile, largeFile) && objectCount(largeTree) == 2048
                  && largeEditor->toPlainText() == largeMerged,
              "Over-limit append modified large document");
        larger.findChild<QAction *>("undo")->trigger();
        waitIdle(larger);
        check(objectCount(largeTree) == 1024 && largeEditor->toPlainText() == largeSource,
              "Expanded append undo did not restore source");
        larger.findChild<QAction *>("redo")->trigger();
        waitIdle(larger);
        check(objectCount(largeTree) == 2048 && largeEditor->toPlainText() == largeMerged,
              "Expanded append redo failed");
        largeEditor->appendPlainText("Extra=(0,0)");
        const auto excessDraft = largeEditor->toPlainText();
        ctrlEnter(largeEditor);
        waitIdle(larger);
        check(largeEditor->toPlainText() == excessDraft && objectCount(largeTree) == 2048
                  && !largeCanvas->isEnabled()
                  && larger.findChild<QLabel *>("notice")->text().contains("2048"),
              "Over-limit draft was not preserved");
        larger.findChild<QAction *>("restore")->trigger();
        waitIdle(larger);
        check(largeEditor->toPlainText() == largeMerged && largeCanvas->isEnabled(),
              "Could not restore valid expanded drawing");
        check(perform(&Studio::saveFile, savedFile), "Expanded native save failed");
        check(perform(&Studio::openFile, savedFile) && objectCount(largeTree) == 2048
                  && largeEditor->toPlainText() == largeMerged && !larger.isWindowModified(),
              "Expanded native save/reopen changed the drawing");
    }

    const auto screenshot = qEnvironmentVariable("GRAPHTYPE_FILE_DROP_SCREENSHOT");
    if (!screenshot.isEmpty()) {
        QTimer capture;
        capture.setInterval(20);
        QObject::connect(&capture, &QTimer::timeout, &studio, [&] {
            auto *modal = qobject_cast<QMessageBox *>(QApplication::activeModalWidget());
            if (modal && modal->objectName() == "dropDrawingDialog") {
                check(modal->grab().save(screenshot), "Cannot save drop workflow evidence");
                modal->findChild<QPushButton *>("dropCancel")->click();
            }
        });
        capture.start();
        drop(canvas, {QUrl::fromLocalFile(targetFile)});
        waitFor([&] { return QFile::exists(screenshot) && studio.idle(); }, "Drop screenshot timed out");
        capture.stop();
    }
}
