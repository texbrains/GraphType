#include "test_helpers.h"
#include "inspector.h"

#include <QCheckBox>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QPushButton>
#include <QSignalSpy>
#include <QScrollBar>
#include <QTest>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QToolButton>

namespace {
void checkLargeObjectGroups() {
    Inspector panel;
    panel.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    panel.resize(390, 700);
    panel.show();
    QJsonArray rows;
    for (int i = 1; i <= 2046; ++i)
        rows.append(QJsonObject{{"id", i}, {"name", QString("P%1").arg(i)}, {"kind", "point"},
                                {"line", i}, {"color", "#252d41"}, {"measure", QJsonArray{i, 0}}});
    panel.updateScene({{"objects", rows}}, true);
    auto *tree = panel.objects;
    auto *group = tree->topLevelItem(0);
    check(tree->topLevelItemCount() == 1 && group->childCount() == 2046 && !group->isExpanded(),
          "Large scenes should open with compact, counted object groups");
    panel.select(2046);
    QApplication::processEvents();
    check(group->isExpanded() && panel.selectedId() == 2046, "Cannot reveal a distant object");
    const int scroll = tree->verticalScrollBar()->value();
    check(scroll > 0, "Selecting the last object did not scroll to its row");
    panel.updateScene({{"objects", rows}}, false);
    QApplication::processEvents();
    group = tree->topLevelItem(0);
    check(tree->verticalScrollBar()->value() == scroll, "Scene rebuild lost the object-list scroll position");
    group->setExpanded(false);
    check(panel.selectedId() == 2046, "Folding the selected object's group changed the selection");
    panel.updateScene({{"objects", rows}}, false);
    check(!tree->topLevelItem(0)->isExpanded() && panel.selectedId() == 2046,
          "Restoring a selected object during rebuild opened its collapsed group");
    panel.select(2046);
    check(tree->topLevelItem(0)->isExpanded(), "Repeated canvas selection did not reveal a folded group");
    auto *search = panel.findChild<QLineEdit *>("objectSearch");
    search->setText("P2046");
    check(objectItem(tree, "P1")->isHidden() && !objectItem(tree, "P2046")->isHidden(),
          "Search did not narrow the large scene to its matching object");
    tree->topLevelItem(0)->setExpanded(false);
    panel.updateScene({{"objects", rows}}, false);
    check(search->text() == "P2046" && !tree->topLevelItem(0)->isExpanded(),
          "Rebuild reset a folded group while filtering");
    search->clear();
    check(tree->topLevelItem(0)->isExpanded() && !objectItem(tree, "P1")->isHidden(),
          "Clearing search did not restore the prior expansion state");
}
}

void checkObjectState() {
    checkLargeObjectGroups();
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
    auto *search = studio.findChild<QLineEdit *>("objectSearch");
    auto *collapse = studio.findChild<QPushButton *>("collapseObjectGroups");
    auto *expand = studio.findChild<QPushButton *>("expandObjectGroups");
    auto *propertiesToggle = studio.findChild<QToolButton *>("toggleProperties");
    auto *details = studio.findChild<QWidget *>("propertyDetails");
    check(search && collapse && expand && propertiesToggle && details, "Missing workspace folding controls");
    auto *pointGroup = objectItem(objects, "A")->parent();
    auto *circleGroup = objectItem(objects, "c")->parent();
    check(objects->topLevelItemCount() == 2 && pointGroup != circleGroup &&
          pointGroup->childCount() == 2 && circleGroup->childCount() == 1 &&
          pointGroup->text(0).contains("(2)"), "Object categories must show accurate counts");
    const bool modifiedBeforeFolding = studio.isWindowModified();
    collapse->click();
    check(!pointGroup->isExpanded() && !circleGroup->isExpanded(), "Collapse all left an object group open");
    click(canvas, a);
    check(pointGroup->isExpanded() && selected() == "A", "Canvas selection did not reveal its object group");
    search->setText("c");
    check(objectItem(objects, "A")->isHidden() && !circleGroup->isHidden() && circleGroup->isExpanded(),
          "Search must filter objects and reveal matching groups");
    search->setText("not an object");
    check(!objects->isVisible(), "A search with no matches still displays the tree");
    click(canvas, b);
    check(search->text().isEmpty() && objects->isVisible() && selected() == "B" &&
          !circleGroup->isExpanded(), "Canvas navigation did not clear the filter or restore group folding");
    propertiesToggle->click();
    check(!details->isVisible() && propertiesToggle->isVisible(), "Properties did not collapse");
    click(canvas, a);
    check(!details->isVisible() && selected() == "A", "Selection reset the folded properties panel");
    propertiesToggle->click();
    check(details->isVisible(), "Could not reopen properties");
    expand->click();
    check(pointGroup->isExpanded() && circleGroup->isExpanded(), "Expand all left a group folded");
    click(objects->viewport(), objects->visualItemRect(circleGroup).center());
    check(!circleGroup->isExpanded(), "Clicking a group header did not fold it");
    check(studio.isWindowModified() == modifiedBeforeFolding && editor->toPlainText() == source,
          "Workspace folding changed drawing content");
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
    check(!objectItem(objects, "c")->parent()->isExpanded(), "Rebuilding the scene lost a collapsed group");
    run("undo");
    check(!objectItem(objects, "c")->parent()->isExpanded(), "Undo lost a collapsed object group");
    run("select");

    auto *row = objectItem(objects, "A");
    const int eye = objects->columnViewportPosition(2) + objects->columnWidth(2) / 2;
    click(objects->viewport(), QPoint(eye, objects->visualItemRect(row).center().y()));
    check(selected() == "A" && !visible->isChecked() && pointLabel->isChecked() && !canvas->canLabel(id),
          "The eye should hide the point and preserve its name setting");
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create test folder");
    const auto file = folder.filePath("hidden.gtype");
    studio.saveFile(file, [](bool ok) { check(ok, "Cannot save object state"); });
    waitIdle(studio);
    studio.openFile(file, [](bool ok) { check(ok, "Cannot reopen hidden objects"); });
    waitIdle(studio);
    objects->setCurrentItem(objectItem(objects, "A"));
    check(!visible->isChecked() && locked->isChecked() && !studio.isWindowModified(),
          "Hidden and locked state did not survive reopening");
    objects->setCurrentItem(objectItem(objects, "c"));
    drag(a);
    check(selected() == "c" && moves.isEmpty() && !pointLabel->isVisible(),
          "A locked center handle must not move or replace the selected circle");
    objects->setCurrentItem(objectItem(objects, "A"));
    toggle(locked);
    toggle(visible);
    check(visible->isChecked() && canvas->canLabel(id), "Showing the point did not restore its name");
    toggle(visible);
    click(canvas, canvas->toWidget({25, 25}));
    drag(a);
    check(selected().isEmpty() && moves.isEmpty(), "Hidden point accepted a drag with no selection");
    objects->setCurrentItem(objectItem(objects, "c"));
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
    objects->setCurrentItem(objectItem(objects, "A"));
    run("lock");
    objects->setCurrentItem(objectItem(objects, "B"));
    run("visibility");
    objects->setCurrentItem(objectItem(objects, "v"));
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
        objects->setCurrentItem(objectItem(objects, QStringList{"A", "B", "edge", "caption"}.at(row)));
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
    check(editor->toPlainText() == original && objectCount(objects) == 4, "Cancel removed an object");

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
    check(objectCount(objects) == 1 && editor->toPlainText().trimmed() == "B=(4,0)",
          "Cascade removed an unrelated object or left a dependent");
    run("undo");
    check(objectCount(objects) == 4 && editor->toPlainText() == original,
          "Cascade must be undone in one step");
    select(3);
    pressDelete(canvas);
    waitIdle(studio);
    check(editor->toPlainText().trimmed() == original.section('\n', 0, 2), "Leaf deletion failed");
}
