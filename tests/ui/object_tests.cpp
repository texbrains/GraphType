#include "test_helpers.h"

#include <QCheckBox>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QPushButton>
#include <QSignalSpy>
#include <QTest>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTreeWidget>

void checkObjectState() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    waitIdle(studio);
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *visible = studio.findChild<QCheckBox *>("visibility");
    auto *pointLabel = studio.findChild<QCheckBox *>("pointLabel");
    auto *locked = studio.findChild<QCheckBox *>("lock");
    check(visible && pointLabel && locked, "Missing object properties");
    auto action = [&](const QString &id) {
        auto *command = studio.findChild<QAction *>(id);
        check(command, "Missing object command");
        return command;
    };
    auto run = [&](const QString &id) {
        auto *command = action(id);
        check(command->isEnabled(), "Unexpectedly disabled command");
        command->trigger();
        waitIdle(studio);
    };
    auto toggle = [&](QCheckBox *box) {
        check(box->isVisible() && box->isEnabled(), "Cannot toggle an object property");
        box->click();
        waitIdle(studio);
    };
    auto selected = [&] {
        return objects->currentItem() ? objects->currentItem()->text(0) : QString();
    };
    auto click = [&](QWidget *target, QPointF position) {
        mouse(target, QEvent::MouseButtonPress, position);
        mouse(target, QEvent::MouseButtonRelease, position);
        waitIdle(studio);
    };
    auto drag = [&](QPointF start) {
        const auto end = start + QPointF(36, -24);
        mouse(canvas, QEvent::MouseButtonPress, start);
        mouse(canvas, QEvent::MouseMove, end);
        waitIdle(studio);
        mouse(canvas, QEvent::MouseButtonRelease, end);
        waitIdle(studio);
    };

    // The center of the circle is empty when A and its temporary handle are hidden.
    const QString source = "A = (0, 0)\nB = (2, 0)\nc = circle(A, B)";
    editor->setPlainText(source);
    run("apply");
    studio.findChild<QTabWidget *>()->setCurrentIndex(0);
    QApplication::processEvents();
    Session engine;
    const auto scene = request(engine, {{"op", "apply"}, {"source", source}});
    const auto handles = points(scene);
    const auto a = location(*canvas, handles["A"]);
    const auto b = location(*canvas, handles["B"]);
    QPointF label;
    for (const auto entry : scene["upsert"].toArray()) {
        const auto part = entry.toObject();
        if (part["label"].toObject()["name"] == "A") {
            const auto box = part["bounds"].toArray();
            label = canvas->toWidget({(box[0].toDouble() + box[2].toDouble()) / 2,
                                      (box[1].toDouble() + box[3].toDouble()) / 2});
        }
    }
    click(canvas, a);
    check(selected() == "A" && visible->isChecked() && pointLabel->isChecked()
              && !locked->isChecked() && !label.isNull(), "Incorrect point defaults");
    const auto id = objects->currentItem()->data(0, Qt::UserRole).toLongLong();
    const QPersistentModelIndex activeRow = objects->currentIndex();
    toggle(pointLabel);
    check(activeRow.isValid() && activeRow == objects->currentIndex(), "Name visibility lost the selected row");
    check(!pointLabel->isChecked() && visible->isChecked() && !canvas->canLabel(id),
          "Hiding the name should keep the point visible");
    run("undo");
    check(pointLabel->isChecked() && canvas->canLabel(id), "Undo did not restore the point name");
    run("redo");
    check(!pointLabel->isChecked() && !canvas->canLabel(id), "Redo did not hide the point name");
    toggle(pointLabel);
    toggle(locked);
    check(locked->isChecked() && !action("rename")->isEnabled() && !action("deleteObject")->isEnabled()
              && !action("color")->isEnabled(), "Locked point still allows edits");
    QSignalSpy moves(canvas, &Canvas::moved);
    QSignalSpy labels(canvas, &Canvas::labelMoved);
    click(canvas, b);
    drag(label);
    check(selected() == "A" && labels.isEmpty(), "Locked label should select its point without moving");
    drag(a);
    check(moves.isEmpty(), "Locked point sent a drag request");
    run("segment");
    click(canvas, a);
    click(canvas, b);
    check(editor->toPlainText().contains("segment(A, B)") && canvas->isEnabled(),
          "A locked point must still be usable for construction");
    run("undo");
    run("select");

    auto *row = objects->topLevelItem(0);
    const int eye = objects->columnViewportPosition(2) + objects->columnWidth(2) / 2;
    click(objects->viewport(), QPoint(eye, objects->visualItemRect(row).center().y()));
    check(selected() == "A" && !visible->isChecked() && pointLabel->isChecked() && !canvas->canLabel(id),
          "The eye should hide the point and preserve its name setting");
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create test folder");
    const auto file = folder.filePath("hidden.json");
    studio.saveFile(file, [](bool ok) { check(ok, "Cannot save object state"); });
    waitIdle(studio);
    studio.openFile(file, [](bool ok) { check(ok, "Cannot reopen hidden objects"); });
    waitIdle(studio);
    objects->setCurrentItem(objects->topLevelItem(0));
    check(!visible->isChecked() && locked->isChecked() && !studio.isWindowModified(),
          "Hidden and locked state did not survive reopening");
    objects->setCurrentItem(objects->topLevelItem(2));
    drag(a);
    check(selected() == "c" && moves.isEmpty() && !pointLabel->isVisible(),
          "A locked center handle must not move or replace the selected circle");
    objects->setCurrentItem(objects->topLevelItem(0));
    toggle(locked);
    toggle(visible);
    check(visible->isChecked() && canvas->canLabel(id), "Showing the point did not restore its name");
    toggle(visible);
    click(canvas, canvas->toWidget({25, 25}));
    drag(a);
    check(selected().isEmpty() && moves.isEmpty(), "Hidden point accepted a drag with no selection");
    objects->setCurrentItem(objects->topLevelItem(2));
    drag(a);
    check(selected() == "c" && moves.size() == 2 && moves.first()[0].toString() == "A"
              && moves.first()[3].toBool() && !moves.last()[3].toBool() && editor->toPlainText() != source,
          "Dragging the hidden center must preview and commit while keeping the circle selected");
    run("undo");
    check(selected() == "c" && editor->toPlainText() == source && !canvas->canLabel(id),
          "One undo should restore the center without revealing it");

    // A collapsed arrow has no outline to pick. Recover it from the list even
    // when its coincident endpoints are hidden and the first one is locked.
    const QString collapsed = "A=(0,0)\nB=(0,0)\nv=arrow(A,B)";
    editor->setPlainText(collapsed);
    run("apply");
    auto *tabs = studio.findChild<QTabWidget *>();
    tabs->setCurrentIndex(0);
    objects->setCurrentItem(objects->topLevelItem(0));
    run("lock");
    objects->setCurrentItem(objects->topLevelItem(1));
    run("visibility");
    objects->setCurrentItem(objects->topLevelItem(2));
    moves.clear();
    const auto origin = canvas->toWidget({450, 320});
    drag(origin);
    check(selected() == "v" && !moves.isEmpty() && moves.last()[0].toString() == "B"
              && editor->toPlainText() != collapsed, "Could not recover a collapsed arrow using its free tip");
}

void checkDeletion() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    studio.activateWindow();
    waitIdle(studio);
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    const QString original = "A=(0,0)\nB=(4,0)\nedge=segment(A,B)\ncaption=formula(edge,\"F\")";
    auto run = [&](const QString &id) {
        auto *command = studio.findChild<QAction *>(id);
        check(command && command->isEnabled(), "Expected an enabled object command");
        command->trigger();
        waitIdle(studio);
    };
    auto select = [&](int row) {
        tabs->setCurrentIndex(0);
        objects->setCurrentItem(objects->topLevelItem(row));
    };
    auto pressDelete = [&](QWidget *target) {
        studio.activateWindow();
        target->setFocus();
        waitFor([&] { return target->hasFocus(); }, "Missing keyboard focus for Delete");
        QTest::keySequence(target, QKeySequence::Delete);
    };
    auto confirm = [&](QWidget *target, const QString &choice, bool canDelete) {
        pressDelete(target);
        auto dialog = [&] { return qobject_cast<QMessageBox *>(QApplication::activeModalWidget()); };
        waitFor([&] { return dialog() && dialog()->objectName() == "deleteConfirmation"; },
                "Missing dependency check");
        auto *box = dialog();
        check(box->informativeText().contains("edge") && box->informativeText().contains("caption"),
              "Missing direct or indirect dependents");
        check(box->defaultButton() && box->defaultButton()->objectName() == "cancelDelete",
              "Deleting dependent objects must require an explicit choice");
        check(bool(box->findChild<QPushButton *>("deleteAll")) == canDelete,
              "Delete availability does not reflect locked dependents");
        auto *button = box->findChild<QPushButton *>(choice);
        check(button, "Missing dependency dialog action");
        button->click();
        waitIdle(studio);
    };
    editor->setPlainText(original);
    run("apply");
    select(0);
    run("locate");
    editor->moveCursor(QTextCursor::Start);
    pressDelete(editor);
    check(editor->toPlainText() == original.mid(1) && studio.idle(), "Delete in Source must edit only text");
    run("restore");
    select(0);
    confirm(canvas, "cancelDelete", true);
    check(editor->toPlainText() == original && objects->topLevelItemCount() == 4, "Cancel removed an object");

    select(3);
    run("lock");
    const QString draft = original + "  # note";
    editor->setPlainText(QString(draft).replace("\"F\"", "\"Q\""));
    run("apply");
    check(editor->toPlainText().contains("\"Q\"") && !canvas->isEnabled(), "Rejected locked edit lost the draft");
    run("restore");
    select(0);
    run("dependents");
    auto *picker = studio.findChild<QDialog *>("dependentObjects");
    check(picker && picker->isVisible(), "Could not inspect dependent objects without deleting");
    auto *results = picker->findChild<QListWidget *>("results");
    auto *search = picker->findChild<QLineEdit *>("search");
    check(results && search && results->count() == 2, "Dependency picker missed a descendant");
    search->setText("caption");
    QTest::keyClick(search, Qt::Key_Return);
    waitIdle(studio);
    check(objects->currentItem() && objects->currentItem()->text(0) == "caption"
              && studio.findChild<QCheckBox *>("lock")->isChecked() && editor->toPlainText() == original,
          "Cannot navigate to a locked indirect dependent");
    select(0);
    confirm(objects, "hideInstead", false);
    check(editor->toPlainText() == original && !studio.findChild<QCheckBox *>("visibility")->isChecked(),
          "Hiding instead of deleting should keep the dependency chain");
    run("undo");
    select(3);
    run("lock");
    select(0);
    confirm(objects, "deleteAll", true);
    check(objects->topLevelItemCount() == 1 && editor->toPlainText().trimmed() == "B=(4,0)",
          "Cascade removed an unrelated object or left a dependent");
    run("undo");
    check(objects->topLevelItemCount() == 4 && editor->toPlainText() == original,
          "Cascade must be undone in one step");
    select(3);
    pressDelete(canvas);
    waitIdle(studio);
    check(editor->toPlainText().trimmed() == original.section('\n', 0, 2), "Leaf deletion failed");
}
