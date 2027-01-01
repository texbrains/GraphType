#include "test_helpers.h"
#include "inspector.h"

#include <QAction>
#include <QCheckBox>
#include <QClipboard>
#include <QDialog>
#include <QMimeData>
#include <QPushButton>
#include <QTest>
#include <QTimer>
#include <algorithm>
#include <QImage>

namespace {
void clickAt(Canvas *canvas, QPointF pos, Qt::KeyboardModifiers mods = Qt::NoModifier) {
    for (auto type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
        QMouseEvent event(type, pos, canvas->mapToGlobal(pos), Qt::LeftButton,
                          type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton, mods);
        QApplication::sendEvent(canvas, &event);
    }
    QApplication::processEvents();
}
}

void checkP0BatchWorkspace() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.resize(1200,800);
    studio.show();
    waitIdle(studio);
    auto *panel = studio.findChild<Inspector *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = panel->source;
    const QString source = "A=(-2,0)\nB=(2,0)\nC=(0,3)\nM=midpoint(A,B)\ns=segment(A,B)\nc=circle(A,B)\nl=line(A,B)";
    editor->setPlainText(source);
    ctrlEnter(editor);
    waitIdle(studio);
    Session model;
    const auto initial = request(model, {{"op","apply"},{"source",source}});
    const auto p = points(initial);
    const auto id = [&](const QString &name) { return objectItem(panel->objects,name)->data(0,Qt::UserRole).toLongLong(); };
    const auto action = [&](const QString &name) {
        auto *a = studio.findChild<QAction *>(name);
        check(a != nullptr, "Missing batch action");
        return a;
    };
    const auto a = location(*canvas,p["A"]);
    const auto b = location(*canvas,p["B"]);
    clickAt(canvas,a);
    clickAt(canvas,b,Qt::ControlModifier);
    check(panel->selectedIds().size()==2 && panel->selectedIds().contains(id("A")) &&
          panel->selectedIds().contains(id("B")), "Canvas Ctrl+click did not create a shared selection");
    clickAt(canvas,b,Qt::ControlModifier);
    check(panel->selectedIds()==QList<qint64>{id("A")}, "Canvas Ctrl+click did not toggle");
    clickAt(canvas,b,Qt::ShiftModifier);
    check(panel->selectedIds().size()==2, "Canvas Shift+click did not add");

    // Move selected free controls together, then one undo must recover exact source.
    const QPoint delta(32,-19);
    mouse(canvas,QEvent::MouseButtonPress,a);
    mouse(canvas,QEvent::MouseMove,a+delta);
    mouse(canvas,QEvent::MouseButtonRelease,a+delta);
    waitIdle(studio);
    const auto moved = editor->toPlainText();
    check(moved != source && moved.contains("M=midpoint(A,B)") && moved.contains("s=segment(A,B)"),
          "Group movement detached a derived construction");
    const auto movedFrame = request(model, {{"op","apply"},{"source",moved}});
    const auto q = points(movedFrame);
    check(std::abs((q["A"]["x"].toDouble()-p["A"]["x"].toDouble())
                    -(q["B"]["x"].toDouble()-p["B"]["x"].toDouble())) < 1e-9
        && std::abs((q["A"]["y"].toDouble()-p["A"]["y"].toDouble())
                    -(q["B"]["y"].toDouble()-p["B"]["y"].toDouble())) < 1e-9,
        "Group drag changed relative point positions");
    action("undo")->trigger();
    waitIdle(studio);
    check(editor->toPlainText()==source, "Group drag was not one atomic undo");

    // Clear selection; box from upper-left to lower-right contains A and B.
    panel->select(0);
    const QPointF low(std::min(a.x(),b.x())-20, a.y()-28), high(std::max(a.x(),b.x())+20, a.y()+28);
    mouse(canvas,QEvent::MouseButtonPress,low);
    mouse(canvas,QEvent::MouseMove,high);
    mouse(canvas,QEvent::MouseButtonRelease,high);
    check(panel->selectedIds().contains(id("A")) && panel->selectedIds().contains(id("B"))
          && !panel->selectedIds().contains(id("C")),
          "Contained marquee did not select the intended geometry");
    check(!panel->selectedIds().contains(id("l")), "Infinite line cannot be fully contained");
    // Reversed-direction (crossing) box selects the infinite line where it crosses.
    panel->select(0);
    const QPointF right(b.x()-10, b.y()-12), left(b.x()-32,b.y()+12);
    mouse(canvas,QEvent::MouseButtonPress,right);
    mouse(canvas,QEvent::MouseMove,left);
    mouse(canvas,QEvent::MouseButtonRelease,left);
    check(panel->selectedIds().contains(id("l")), "Crossing marquee did not select an infinite line");

    panel->selectMany({id("A"),id("B")},id("A"));
    panel->visibleCheck->click();
    waitIdle(studio);
    check(panel->visibleCheck->checkState() == Qt::Unchecked && objectItem(panel->objects,"A")->data(2,Qt::AccessibleTextRole) ==
          objectItem(panel->objects,"B")->data(2,Qt::AccessibleTextRole),
          "Batch visibility did not apply uniformly");
    action("undo")->trigger();
    waitIdle(studio);
    check(editor->toPlainText()==source && panel->visibleCheck->checkState() == Qt::Checked, "Visibility changed source or one undo did not restore both objects");

    // Native clipboard transports selected roots plus hidden upstream dependencies.
    panel->selectMany({id("s"),id("c")},id("s"));
    action("copyObjects")->trigger();
    waitIdle(studio);
    const auto *mime = QApplication::clipboard()->mimeData();
    check(mime && mime->hasFormat("application/x-graphtype-objects+json")
          && mime->text().contains("A=(-2,0)"),"Clipboard omitted construction dependencies");
    action("pasteObjects")->trigger();
    waitIdle(studio);
    check(objectCount(panel->objects)==11 && panel->selectedIds().size()==2
          && editor->toPlainText().contains("s_2") && editor->toPlainText().contains("c_2"),
          "Pasted graph did not preserve editable dependency closure");
    check(id("s")!=id("s_2"),"Paste reused an existing stable identity");
    action("undo")->trigger();
    waitIdle(studio);
    check(editor->toPlainText()==source && objectCount(panel->objects)==7, "Paste was not a single undo");

    panel->selectMany({id("A"),id("B")},id("A"));
    action("deleteObject")->trigger();
    waitFor([&] { return studio.findChild<QDialog *>("deleteConfirmation") != nullptr; }, "Missing multi-delete confirmation");
    auto *dialog=studio.findChild<QDialog *>("deleteConfirmation");
    dialog->findChild<QPushButton *>("cancelDelete")->click();
    waitIdle(studio);
    check(editor->toPlainText()==source,"Discarded multi-delete changed document");
    action("deleteObject")->trigger();
    waitFor([&] {
        const auto children=studio.findChildren<QDialog *>("deleteConfirmation");
        return std::any_of(children.begin(),children.end(),[](auto *d){return d->isVisible();});
    }, "Missing second multi-delete confirmation");
    for (auto *d:studio.findChildren<QDialog *>("deleteConfirmation"))
        if (d->isVisible()) { d->findChild<QPushButton *>("deleteAll")->click(); break; }
    waitIdle(studio);
    check(objectCount(panel->objects)==1 && editor->toPlainText().trimmed()=="C=(0,3)",
          "Multi-delete did not remove dependent union");
    action("undo")->trigger();
    waitIdle(studio);
    check(editor->toPlainText()==source && objectCount(panel->objects)==7,
          "Cascade deletion was not one atomic undo");
    QApplication::clipboard()->clear();

    // Actual Qt raster playback for independent component alpha. A red fill
    // at 25% over white produces (255,191,191) even with a separate blue stroke.
    Canvas alphaCanvas(nullptr);
    alphaCanvas.setAttribute(Qt::WA_DontShowOnScreen);
    alphaCanvas.resize(940,680);
    alphaCanvas.show();
    Session alphaEngine;
    const auto initialAlpha = request(alphaEngine, {{"op","new"},{"source","A=(0,0)\nB=(2,0)\nc=circle(A,B)"}});
    check(alphaCanvas.display(initialAlpha),"Cannot display opacity fixture");
    const auto centerPoint = location(alphaCanvas,points(initialAlpha)["A"]);
    const auto alphaFrame = request(alphaEngine, {{"op","batch"},{"edits",QJsonArray{
        QJsonObject{{"op","visibility"},{"name","A"},{"visible",false}},
        QJsonObject{{"op","visibility"},{"name","B"},{"visible",false}},
        QJsonObject{{"op","style"},{"name","c"},{"color","#0000ff"},{"strokeOpacity",0.5},{"fill","#ff0000"},{"fillOpacity",0.25}}
    }}});
    check(alphaCanvas.display(alphaFrame),"Cannot render independent alpha");
    auto pixel = alphaCanvas.grab().toImage().pixelColor(centerPoint);
    check(pixel.red()>=250 && std::abs(pixel.green()-191)<=2 && std::abs(pixel.blue()-191)<=2,
          "Qt fill did not composite at independent 25% alpha");
    const auto transparent = request(alphaEngine, {{"op","style"},{"name","c"},{"strokeOpacity",0.},{"fillOpacity",0.}});
    check(alphaCanvas.display(transparent),"Cannot hide independent alpha components");
    check(alphaCanvas.grab().toImage().pixelColor(centerPoint)==QColor(Qt::white),
          "A zero-alpha fill still paints ink");
}
