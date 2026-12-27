#include "test_helpers.h"

#include <QContextMenuEvent>
#include <QDialog>
#include <QMenu>
#include <QTabWidget>
#include <QTest>
#include <QToolButton>
#include <QTreeWidget>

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
