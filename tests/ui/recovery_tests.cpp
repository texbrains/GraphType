#include "engine.h"
#include "inspector.h"
#include "style_editor.h"
#include "test_helpers.h"

#include <QCheckBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFile>
#include <QFileDialog>
#include <QJsonDocument>
#include <QMessageBox>
#include <QLockFile>
#include <QPushButton>
#include <QSignalSpy>
#include <QTemporaryDir>
#include <QTimer>
#include <QTreeWidget>

#include <functional>
#include <memory>
#include <utility>

namespace {
// Hold the real engine's reply after it has processed a command. The window
// cannot tell whether the operation took effect in the disconnected process.
class InterruptedEngine final : public Engine {
    std::unique_ptr<Engine> backend = makeEngine();

public:
    InterruptedEngine() {
        connect(backend.get(), &Engine::lost, this, &Engine::lost);
        connect(backend.get(), &Engine::reply, this,
                [this](quint64 generation, quint64 id, const QJsonObject &result) {
            if (std::exchange(holdNext, false)) {
                check(result["ok"].toBool(), "The interrupted edit must have reached the engine");
                delayed = [this, generation, id, result] {
                    emit reply(generation, id, result);
                    emit lost(generation, "Late process exit");
                };
                return;
            }
            if (result["reset"].toBool())
                frame = result;
            emit reply(generation, id, result);
        });
    }

    void send(quint64 generation, quint64 id, const QJsonObject &command) override {
        current = generation;
        if (offline) {
            QTimer::singleShot(0, this, [this, generation] { emit lost(generation, "Startup failed"); });
            return;
        }
        if (command["op"] == "move" && !command["preview"].toBool())
            ++releases;
        backend->send(generation, id, command);
    }

    quint64 current = 0;
    int releases = 0;
    bool offline = true;
    bool holdNext = false;
    std::function<void()> delayed;
    QJsonObject frame;
};
}

void checkRecovery() {
    auto engine = std::make_unique<InterruptedEngine>();
    auto *wire = engine.get();
    Studio studio(std::move(engine));
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    auto *retry = studio.findChild<QPushButton *>("retryEngine");
    auto *snapshot = studio.findChild<QPushButton *>("saveSnapshot");
    auto *panel = studio.findChild<Inspector *>();
    auto *source = panel->source;
    auto *canvas = studio.findChild<Canvas *>();
    check(retry && snapshot, "Missing offline recovery controls");
    auto reconnect = [&] {
        waitFor([&] { return retry->isVisible() && retry->isEnabled(); }, "Cannot retry a failed engine start");
        const auto previous = wire->current;
        wire->offline = false;
        retry->click();
        waitFor([&] { return wire->current > previous && studio.idle(); }, "Manual recovery did not finish");
        check(!retry->isVisible() && !snapshot->isVisible() && studio.isEnabled(), "Editor stayed offline");
    };
    auto run = [&](const QString &name) {
        auto *action = studio.findChild<QAction *>(name);
        check(action && action->isEnabled(), "Command unavailable after recovery");
        action->trigger();
        waitIdle(studio);
    };

    reconnect();
    const QString drawing = "# 📐\nA=(0,0)\nB=(4,0)\nsize=measure(edge)\nedge=segment(A,B)";
    source->setPlainText(drawing);
    run("apply");
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create recovery test directory");
    const auto file = folder.filePath("original.gtype");
    studio.saveFile(file, [](bool ok) { check(ok, "Failed to save the initial drawing"); });
    waitIdle(studio);
    auto saved = [&] {
        QFile input(file);
        check(input.open(QIODevice::ReadOnly), "Cannot read the saved drawing");
        return input.readAll();
    };
    const auto initial = saved();
    panel->objects->setCurrentItem(objectItem(panel->objects, "edge"));
    const auto edge = panel->selectedId();
    run("lock");
    check(studio.isWindowModified() && panel->lockedCheck->isChecked(), "Expected an unsaved lock");

    const auto generation = wire->current;
    source->moveCursor(QTextCursor::End);
    source->insertPlainText("\nunfinished=measure(missing)");
    const auto draft = source->toPlainText();
    run("apply");
    check(wire->current == generation && panel->hasDraft(), "A rejected edit restarted the engine");
    wire->offline = true;
    emit wire->lost(generation, "Idle disconnect");
    waitFor([&] { return snapshot->isVisible() && snapshot->isEnabled(); }, "No way to save offline");
    const auto recovered = folder.filePath("copy.gtype");
    QLockFile copyLock(DocumentIo::canonicalTarget(recovered) + ".graphtype-save.lock");
    check(copyLock.tryLock(0), "Could not lock offline copy fixture");
    auto chooseCopy = [&] {
        QTimer::singleShot(0, &studio, [&] {
            auto *dialog = qobject_cast<QFileDialog *>(QApplication::activeModalWidget());
            check(dialog && dialog->objectName() == "snapshotSaveDialog", "No destination dialog for confirmed copy retry");
            dialog->selectFile(recovered);
            dialog->findChild<QDialogButtonBox *>()->button(QDialogButtonBox::Save)->click();
        });
    };
    chooseCopy();
    snapshot->click();
    check(!QFile::exists(recovered) && saved() == initial && studio.isWindowModified(),
          "Failed offline copy altered original or save status");
    copyLock.unlock();
    // Engine outage is first in the banner. Dismiss its overlay (not its issue)
    // to retry the distinct confirmed-copy failure, while remaining offline.
    studio.findChild<QPushButton *>("feedbackDismiss")->click();
    auto *retryCopy = studio.findChild<QPushButton *>("feedbackRetry");
    check(retryCopy->isVisible(), "No retry for failed offline copy");
    chooseCopy();
    retryCopy->click();
    QFile copy(recovered);
    check(copy.open(QIODevice::ReadOnly), "Failed to save during an engine outage");
    const auto snapshotDoc = QJsonDocument::fromJson(copy.readAll()).object();
    check(snapshotDoc["source"] == drawing && snapshotDoc["objects"].toObject()["edge"].toObject()["locked"].toBool()
              && saved() == initial && source->toPlainText() == draft && studio.isWindowModified(),
          "Offline save must preserve confirmed edits without overwriting the source draft or original file");
    reconnect();
    check(source->toPlainText() == draft && !canvas->isEnabled() && source->document()->isUndoAvailable(),
          "Recovery replaced the uncommitted source or cleared its history");
    source->undo();
    check(source->toPlainText() == drawing && canvas->isEnabled(), "Could not undo the draft locally");
    source->redo();
    check(source->toPlainText() == draft, "Could not redo the draft locally");
    source->undo();
    check(panel->selectedId() == edge && panel->lockedCheck->isChecked() && studio.isWindowModified()
              && !studio.findChild<QAction *>("undo")->isEnabled()
              && !studio.findChild<QAction *>("redo")->isEnabled(),
          "Recovery lost the selection or lock, marked the drawing saved, or retained unavailable history");
    const auto manual = wire->current;
    run("restartEngine");
    check(wire->current > manual && source->document()->isRedoAvailable() && panel->selectedId() == edge,
          "Restarting a healthy session lost local redo or selection");
    source->redo();
    check(source->toPlainText() == draft, "Restart did not preserve a draft undone back to committed text");
    source->undo();

    auto interrupt = [&] {
        waitFor([&] { return bool(wire->delayed); }, "The expected request did not arrive");
        const auto old = wire->current;
        emit wire->lost(old, "Lost acknowledgement");
        waitFor([&] { return wire->current > old; }, "Automatic recovery stalled");
        const auto active = wire->current;
        // Deliver the old reply while the new process is waiting for its full frame.
        std::exchange(wire->delayed, {})();
        waitIdle(studio);
        check(active == wire->current && !retry->isVisible() && source->toPlainText() == drawing
                  && wire->frame["document"].toObject()["source"] == drawing,
              "Late signals changed the recovered drawing or restarted the replacement engine");
    };
    auto preview = [&] {
        const auto handles = points(wire->frame);
        check(handles.contains("A"), "Missing recovered point");
        const auto start = location(*canvas, handles["A"]);
        const auto end = start + QPoint(48, -32);
        QSignalSpy applied(&studio, &Studio::previewApplied);
        mouse(canvas, QEvent::MouseButtonPress, start);
        mouse(canvas, QEvent::MouseMove, end);
        waitFor([&] { return !applied.isEmpty(); }, "Cannot preview a drag on the recovered canvas");
        return end;
    };

    // Losing the mouse grab may suppress the release event altogether.
    const auto noRelease = preview();
    const auto afterGrab = folder.filePath("after-grab.svg");
    studio.exportFile(afterGrab, "svg", [](bool ok) { check(ok, "Lost grab blocked export"); });
    QEvent ungrab(QEvent::UngrabMouse);
    QApplication::sendEvent(canvas, &ungrab);
    waitIdle(studio);
    mouse(canvas, QEvent::MouseMove, noRelease);
    check(QFile::exists(afterGrab) && wire->releases == 0 && studio.idle() && source->toPlainText() == drawing,
          "Losing the mouse grab left a live gesture or held the file queue");

    // Losing a preview cancels the gesture, including the later button release.
    const auto moved = preview() + QPoint(16, -16);
    wire->holdNext = true;
    mouse(canvas, QEvent::MouseMove, moved);
    interrupt();
    mouse(canvas, QEvent::MouseButtonRelease, moved);
    waitIdle(studio);
    check(wire->releases == 0 && source->toPlainText() == drawing, "Interrupted drag committed after restart");

    // Let Rust accept the release, then lose its reply while file operations wait.
    const auto end = preview();
    wire->holdNext = true;
    mouse(canvas, QEvent::MouseButtonRelease, end);
    const auto output = folder.filePath("queued.svg");
    int saves = 0, exports = 0;
    studio.saveFile(file, [&](bool ok) {
        check(!ok, "Saved an unconfirmed release");
        ++saves;
    });
    studio.exportFile(output, "svg", [&](bool ok) {
        check(!ok, "Exported an unconfirmed release");
        ++exports;
    });
    interrupt();
    check(saves == 1 && exports == 1 && wire->releases == 1 && !QFile::exists(output) && saved() == initial
              && studio.isWindowModified(), "Pending file jobs were not cancelled exactly once or the edit replayed");
    mouse(canvas, QEvent::MouseButtonRelease, preview());
    waitIdle(studio);
    check(wire->releases == 2 && source->toPlainText() != drawing, "Cannot commit after a lost acknowledgement");
    run("undo");
    check(source->toPlainText() == drawing, "Undo after restart did not return to the last confirmed drawing");

    const auto beforeCancel = wire->current;
    QTimer::singleShot(0, &studio, [&] {
        auto *dialog = studio.findChild<QMessageBox *>();
        check(dialog && dialog->isVisible(), "Expected a warning before losing drawing history");
        dialog->reject();
    });
    run("restartEngine");
    check(wire->current == beforeCancel && studio.findChild<QAction *>("redo")->isEnabled(),
          "Cancelling a restart changed the process or lost drawing redo");

    // A lost reply to an export or the apply step of Save must not touch files.
    wire->holdNext = true;
    studio.exportFile(output, "svg", [&](bool ok) {
        check(!ok, "An interrupted export should fail");
        ++exports;
    });
    interrupt();
    check(exports == 2 && !QFile::exists(output), "Export wrote the result of a cancelled request");
    panel->select(edge);
    run("lock");
    run("style");
    auto *style = studio.findChild<StyleEditor *>();
    check(style && style->isVisible(), "No style editor for the unlocked segment");
    auto *opacity = style->findChild<QDoubleSpinBox *>("opacity");
    check(opacity, "No opacity control");
    opacity->setValue(61);
    wire->offline = true;
    emit wire->lost(wire->current, "Disconnected while editing style");
    waitFor([&] { return retry->isVisible(); }, "Recovery controls unavailable during a style edit");
    check(!style->isVisible(), "An unfinished dialog blocked manual retry");
    reconnect();
    check(style->isVisible() && opacity->value() == 61, "Recovery discarded unfinished style input");
    style->findChild<QPushButton *>("apply")->click();
    waitIdle(studio);
    check(studio.findChild<QAction *>("undo")->isEnabled(), "Recovered style input was not applied");
    source->moveCursor(QTextCursor::End);
    source->insertPlainText("\nC=(0,3)");
    const auto pending = source->toPlainText();
    wire->holdNext = true;
    studio.saveFile(file, [&](bool ok) {
        check(!ok, "An unconfirmed source edit should not be saved");
        ++saves;
    });
    waitFor([&] { return bool(wire->delayed); }, "Save did not apply its source first");
    check(!studio.close(), "Close proceeded while a source save was unresolved");
    emit wire->lost(wire->current, "Save lost its reply");
    waitIdle(studio);
    std::exchange(wire->delayed, {})();
    const auto restored = wire->frame["document"].toObject();
    check(studio.isVisible() && saves == 2 && saved() == initial && source->toPlainText() == pending && studio.isWindowModified()
              && !retry->isVisible() && restored["source"] == drawing
              && restored["objects"].toObject()["edge"].toObject()["opacity"].toDouble() == 0.61,
          "Failure while saving replaced the draft, confirmed drawing or existing file");
}
