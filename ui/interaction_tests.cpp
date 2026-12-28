#include "test_helpers.h"

#include <QContextMenuEvent>
#include <QDialog>
#include <QFile>
#include <QInputDialog>
#include <QJsonDocument>
#include <QLineEdit>
#include <QListWidget>
#include <QMenu>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTest>
#include <QToolButton>
#include <QTreeWidget>
#include <QWheelEvent>

void checkInteractions(Studio &studio, const QJsonObject &scene) {
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    const auto handles = points(scene);
    const auto p = location(*canvas, handles["P"]);
    const auto q = location(*canvas, handles["Q"]);
    const auto original = editor->toPlainText();
    auto action = [&](const QString &name) {
        auto *command = studio.findChild<QAction *>(name);
        check(command, "Command not registered");
        return command;
    };
    auto *segment = studio.findChild<QToolButton *>("segment");
    check(segment->defaultAction() == action("segment") && segment->toolTip().contains("L"),
          "Tool must share its command and show its shortcut");
    canvas->setFocus();
    studio.activateWindow();
    waitFor([&] { return canvas->hasFocus(); }, "Canvas did not receive keyboard focus");
    QTest::keyClick(canvas, Qt::Key_L);
    check(segment->isChecked(), "L must select the segment tool on the canvas");
    mouse(canvas, QEvent::MouseButtonPress, p);
    mouse(canvas, QEvent::MouseButtonRelease, p);
    QTest::keyClick(canvas, Qt::Key_Escape);
    check(action("select")->isChecked() && editor->toPlainText() == original, "Escape must cancel construction");
    QTest::keyClick(canvas, Qt::Key_B, Qt::ControlModifier);
    check(!tabs->isVisible(), "Sidebar shortcut did not hide the panel");
    QTest::keyClick(canvas, Qt::Key_F4);
    check(tabs->isVisible() && tabs->currentIndex() == 1 && editor->textCursor().blockNumber() == 1,
          "F4 missed the selected point");
    editor->setFocus();
    QTest::keyClick(editor, Qt::Key_C);
    check(editor->toPlainText().contains("cP =") && action("select")->isChecked() && !action("rename")->isEnabled(),
          "Typing in Source must edit the draft and suspend object commands");
    QTest::keyClick(editor, Qt::Key_Z, Qt::ControlModifier);
    check(editor->toPlainText() == original && canvas->isEnabled(), "Text undo must restore the applied source");
    QTest::keySequence(editor, QKeySequence::Redo);
    check(editor->toPlainText().contains("cP ="), "Redo must recover the text undone at the draft boundary");
    const auto cursor = editor->cursorRect().center();
    QContextMenuEvent textMenu(QContextMenuEvent::Mouse, cursor, editor->viewport()->mapToGlobal(cursor));
    QApplication::sendEvent(editor->viewport(), &textMenu);
    auto *popup = qobject_cast<QMenu *>(QApplication::activePopupWidget());
    check(popup && popup->actions().contains(action("apply")) && popup->actions().contains(action("restore")),
          "Source menu must support applying and reverting the draft");
    popup->setActiveAction(action("restore"));
    QTest::keyClick(popup, Qt::Key_Return);
    check(editor->toPlainText() == original, "Source menu did not revert the draft");
    tabs->setCurrentIndex(0);
    canvas->setFocus();
    QApplication::processEvents();

    auto hover = [](QWidget *widget, QPoint position) {
        QMouseEvent move(QEvent::MouseMove, position, widget->mapToGlobal(position), Qt::NoButton,
                         Qt::NoButton, Qt::NoModifier);
        QApplication::sendEvent(widget, &move);
    };
    const auto image = canvas->grab().toImage();
    hover(canvas, q);
    const auto overPoint = canvas->grab().toImage();
    check(canvas->toolTip().contains("Q") && overPoint != image && objects->currentItem()->text(0) == "P",
          "Hover must preview a different point without selecting it");
    QEvent leave(QEvent::Leave);
    QApplication::sendEvent(canvas, &leave);
    check(canvas->toolTip().isEmpty() && canvas->grab().toImage() == image, "Hover survived pointer exit");
    auto *row = objects->topLevelItem(1);
    hover(objects->viewport(), objects->visualItemRect(row).center());
    check(canvas->grab().toImage() == overPoint, "List hover and canvas hover must agree");
    QApplication::sendEvent(objects->viewport(), &leave);

    auto menuAt = [&](QWidget *target, QPoint at) {
        QContextMenuEvent request(QContextMenuEvent::Mouse, at, target->mapToGlobal(at));
        QApplication::sendEvent(target, &request);
        auto *menu = qobject_cast<QMenu *>(QApplication::activePopupWidget());
        check(menu, "Expected a context menu");
        return menu;
    };
    auto *menu = menuAt(canvas, q);
    check(objects->currentItem()->text(0) == "Q" && menu->actions().contains(action("locate"))
              && menu->actions().contains(action("rename")) && menu->actions().contains(action("color")),
          "The context menu must target the object under the pointer");
    menu->setActiveAction(action("locate"));
    QTest::keyClick(menu, Qt::Key_Return);
    check(tabs->currentIndex() == 1 && editor->textCursor().blockNumber() == 2,
          "Context menu did not locate the right-clicked point");
    tabs->setCurrentIndex(0);
    QApplication::processEvents();
    menu = menuAt(objects->viewport(), objects->visualItemRect(objects->topLevelItem(0)).center());
    check(objects->currentItem()->text(0) == "P" && menu->actions().contains(action("rename")),
          "List context menu targeted another object");
    menu->close();
    menu = menuAt(canvas, canvas->toWidget({40, 40}).toPoint());
    check(!objects->currentItem() && menu->actions().contains(action("circle")) && menu->actions().contains(action("fit")),
          "Blank canvas menu must offer tools and view commands");
    menu->close();
    action("shortcuts")->trigger();
    auto *guide = studio.findChild<QDialog *>("shortcutGuide");
    check(guide && guide->isVisible(), "Cannot open the shortcut guide");
    guide->close();
    tabs->setCurrentIndex(1);
    mouse(canvas, QEvent::MouseButtonPress, p);
    mouse(canvas, QEvent::MouseButtonRelease, p);
    waitIdle(studio);
    check(editor->toPlainText() == original && canvas->grab().toImage() == image,
          "Inspecting commands or hovering altered the drawing");
}

void checkWorkspace(Studio &studio) {
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto action = [&](const QString &id) {
        auto *item = studio.findChild<QAction *>(id);
        check(item && item->isEnabled(), "Missing or disabled workspace command");
        return item;
    };
    auto choose = [&](const QString &dialog, const QString &id) {
        auto *picker = studio.findChild<QDialog *>(dialog);
        check(picker && picker->isVisible(), "Picker did not open");
        auto *search = picker->findChild<QLineEdit *>("search");
        auto *list = picker->findChild<QListWidget *>("results");
        search->setText(id);
        check(list->currentItem() && list->currentItem()->data(Qt::UserRole) == id,
              "Searching the picker did not select the intended action");
        QTest::keyClick(search, Qt::Key_Return);
        waitIdle(studio);
    };
    canvas->setFocus();
    studio.activateWindow();
    waitFor([&] { return canvas->hasFocus(); }, "Cannot focus canvas for palette");
    QTest::keyClick(canvas, Qt::Key_P, Qt::ControlModifier | Qt::ShiftModifier);
    choose("commandPalette", "examples");
    choose("exampleLibrary", "incline");
    check(editor->toPlainText().contains("formula(weight,") && !studio.isWindowModified()
              && !studio.findChild<QAction *>("undo")->isEnabled(), "Example did not start a fresh drawing");
    action("examples")->trigger();
    choose("exampleLibrary", "midline");
    const auto original = editor->toPlainText();
    check(original.contains("midline = segment(D, E)"), "Midline example not loaded");
    Session engine;
    const auto scene = request(engine, {{"op", "new"}, {"source", original}});
    const auto handles = points(scene);
    const QPointF pivot(320, 270);
    const auto cursor = canvas->toWidget(pivot);
    const auto corner = canvas->toWidget({});
    QWheelEvent wheel(cursor, canvas->mapToGlobal(cursor), {}, QPoint(0, 120), Qt::NoButton,
                      Qt::NoModifier, Qt::NoScrollPhase, false);
    QApplication::sendEvent(canvas, &wheel);
    check(QLineF(cursor, canvas->toWidget(pivot)).length() < 0.01 && corner != canvas->toWidget({}),
          "Wheel zoom did not keep the cursor's page coordinate");
    const QPointF pan(25, 33);
    QTest::keyPress(canvas, Qt::Key_Space);
    mouse(canvas, QEvent::MouseButtonPress, cursor);
    mouse(canvas, QEvent::MouseMove, cursor + pan);
    mouse(canvas, QEvent::MouseButtonRelease, cursor + pan);
    QTest::keyRelease(canvas, Qt::Key_Space);
    check(QLineF(cursor + pan, canvas->toWidget(pivot)).length() < 0.01, "Space drag did not pan");
    action("resetView")->trigger();
    check(canvas->toWidget({}) == corner && !studio.isWindowModified(), "Navigation changed the drawing");

    QPointF label;
    for (const auto entry : scene["upsert"].toArray()) {
        const auto part = entry.toObject();
        if (part["label"].toObject()["name"] == "D") {
            const auto box = part["bounds"].toArray();
            label = canvas->toWidget({(box[0].toDouble() + box[2].toDouble()) / 2,
                                      (box[1].toDouble() + box[3].toDouble()) / 2});
        }
    }
    check(!label.isNull(), "Missing midpoint label");
    auto tap = [&](QPointF at) {
        mouse(canvas, QEvent::MouseButtonPress, at);
        mouse(canvas, QEvent::MouseButtonRelease, at);
        waitIdle(studio);
    };
    tap(label);
    check(!studio.isWindowModified(), "Clicking a label committed a drag");
    mouse(canvas, QEvent::MouseButtonPress, label);
    mouse(canvas, QEvent::MouseMove, label + pan);
    mouse(canvas, QEvent::MouseButtonRelease, label + 2 * pan);
    waitIdle(studio);
    check(studio.isWindowModified() && editor->toPlainText() == original, "Label drag changed the construction");
    const auto at = (label + 2 * pan).toPoint();
    QContextMenuEvent context(QContextMenuEvent::Mouse, at, canvas->mapToGlobal(at));
    QApplication::sendEvent(canvas, &context);
    auto *menu = qobject_cast<QMenu *>(QApplication::activePopupWidget());
    check(menu && menu->actions().contains(action("resetLabel")), "No reset command on a moved label");
    menu->setActiveAction(action("resetLabel"));
    QTest::keyClick(menu, Qt::Key_Return);
    waitIdle(studio);
    check(!studio.isWindowModified(), "Resetting a label did not restore the automatic drawing");
    action("undo")->trigger();
    waitIdle(studio);
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create test folder");
    const auto path = folder.filePath("labels.json");
    studio.saveFile(path);
    waitIdle(studio);
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Cannot read label drawing");
    const auto doc = QJsonDocument::fromJson(file.readAll()).object();
    check(doc["objects"].toObject()["D"].toObject()["offset"].isArray(), "Lost manual label in native save");
    studio.openFile(path);
    waitIdle(studio);
    tap(label + 2 * pan);
    action("resetLabel")->trigger();
    waitIdle(studio);
    action("arrow")->trigger();
    tap(location(*canvas, handles["B"]));
    tap(location(*canvas, handles["C"]));
    check(editor->toPlainText().contains("v = arrow(B, C)"), "Arrow tool did not use its two endpoints");
    action("formula")->trigger();
    tap((location(*canvas, handles["B"]) + location(*canvas, handles["C"])) / 2);
    auto *input = studio.findChild<QInputDialog *>("formulaInput");
    check(input && input->isVisible(), "Formula tool did not request LaTeX");
    input->setTextValue("\\vec{F}");
    input->accept();
    waitIdle(studio);
    check(editor->toPlainText().contains("formula(v, \"\\\\vec{F}\")") && canvas->isEnabled(),
          "Formula input did not create a valid arrow annotation");
    const auto applied = editor->toPlainText();
    tap(location(*canvas, handles["A"]));
    input = qobject_cast<QInputDialog *>(QApplication::activeModalWidget());
    check(input, "Cannot add another formula");
    input->setTextValue("\\frac{");
    input->accept();
    waitIdle(studio);
    check(editor->toPlainText().contains("\\\\frac{") && !canvas->isEnabled(),
          "A rejected formula must remain in the source draft");
    action("palette")->trigger();
    auto *palette = QApplication::activeModalWidget();
    check(palette && palette->objectName() == "commandPalette", "Missing command palette for a draft");
    auto *search = palette->findChild<QLineEdit *>("search");
    search->setText("arrow");
    check(!palette->findChild<QListWidget *>("results")->currentItem(), "Draft allowed a drawing tool");
    search->setText("restore");
    QTest::keyClick(search, Qt::Key_Return);
    waitIdle(studio);
    check(canvas->isEnabled() && editor->toPlainText() == applied, "Palette did not revert the rejected draft");
}
