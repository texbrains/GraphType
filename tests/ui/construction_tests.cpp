#include "test_helpers.h"

#include <QMenu>
#include "inspector.h"
#include "editor/source_editor.h"
#include <QComboBox>
#include <QTableWidget>
#include <QCheckBox>
#include <QDialog>
#include <QPushButton>
#include <QTemporaryDir>
#include <QFile>
#include <QSignalSpy>
#include <QTest>
#include <QToolButton>

void checkConstructionTools() {
    using Tool = Canvas::Tool;
    Session engine;
    Canvas canvas(nullptr);
    canvas.setAttribute(Qt::WA_DontShowOnScreen);
    canvas.resize(950, 680);
    canvas.show();
    const auto initial = request(engine, {{"op", "new"}, {"source",
        "A=(0,0)\nB=(4,0)\nC=(0,3)\nP=(5,3)\ns=segment(A,B)\nl=line(A,C)\nc=circle(A,B)"}});
    check(canvas.display(initial), "Missing construction frame");
    const auto pts = points(initial);
    const auto a = location(canvas, pts["A"]);
    const auto b = location(canvas, pts["B"]);
    const auto c = location(canvas, pts["C"]);
    const auto p = location(canvas, pts["P"]);
    const auto edge = (a + b) / 2;
    const auto line = (a + c) / 2;
    const auto circle = a - (b - a);
    QSignalSpy added(&canvas, &Canvas::add);
    auto click = [&](QPoint at, Qt::KeyboardModifiers modifiers = {}) {
        QTest::mouseClick(&canvas, Qt::LeftButton, modifiers, at);
    };
    auto construct = [&](Tool tool, QList<QPoint> choices, const QString &expected,
                         Qt::KeyboardModifiers last = {}) {
        canvas.setTool(tool);
        const auto end = choices.takeLast();
        for (const auto choice : choices) {
            click(choice);
            check(added.isEmpty(), "Committed an incomplete construction");
        }
        click(end, last);
        if (added.size() != 1 || added.first()[1].toString() != expected)
            qFatal("Expected %s, got %s", qPrintable(expected),
                   added.isEmpty() ? "no construction" : qPrintable(added.first()[1].toString()));
        added.clear();
    };
    construct(Tool::Line, {b, c}, "line(B, C)");
    construct(Tool::Intersect, {line, circle}, "intersect(l, c, 2)", Qt::ShiftModifier);
    construct(Tool::Foot, {p, edge}, "foot(P, s)");
    construct(Tool::Parallel, {c, edge}, "parallel(C, s)");
    construct(Tool::Perpendicular, {b, line}, "perpendicular(B, l)");
    construct(Tool::Bisector, {b, a, c}, "bisector(B, A, C)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l, 2)", Qt::ShiftModifier);
    construct(Tool::Tangent, {p, circle}, "tangent(P, c, 2)", Qt::ShiftModifier);
    construct(Tool::Angle, {b, a, c}, "angle(B, A, C)");
    construct(Tool::RightAngle, {c, a, b}, "rightangle(C, A, B)");
    construct(Tool::Ticks, {edge}, "ticks(s, 2)", Qt::ShiftModifier);
    construct(Tool::ParallelMark, {edge}, "parallelmark(s, 3)", Qt::ControlModifier);
    canvas.setTool(Tool::Foot);
    click(p);
    click(circle);
    check(added.isEmpty(), "Foot tool accepted a circle");
    canvas.setTool(Tool::Select);
    construct(Tool::Foot, {c, edge}, "foot(C, s)");

    canvas.setTool(Tool::Select);
    QSignalSpy selected(&canvas, &Canvas::selected);
    const auto fill = request(engine, {{"op", "style"}, {"name", "c"}, {"fill", "#f0f3fb"}});
    check(canvas.display(fill), "Cannot display a filled circle");
    click((a + b + c) / 3);
    const auto circleId = fill["itemUpdates"].toObject()["c"].toObject()["id"].toInteger();
    check(selected.size() == 1 && selected.first().first().toLongLong() == circleId,
          "Clicking the interior did not select the filled circle");
    click(edge);
    check(selected.last().first() != selected.first().first(), "Fill intercepted a segment selection");

    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    waitIdle(studio);
    for (const auto *group : {"constructions", "marks"}) {
        auto *button = studio.findChild<QToolButton *>(group);
        check(button && button->defaultAction()->menu(), "Missing drawing tool menu");
        for (auto *command : button->defaultAction()->menu()->actions()) {
            check(command->isEnabled() && !command->icon().isNull(), "Unavailable drawing tool");
            command->trigger();
            check(command->isChecked() && button->isChecked(), "Tool menu lost its active selection");
        }
    }
}


void checkPathTools() {
    using Tool=Canvas::Tool;
    Session engine;
    Canvas canvas(nullptr);
    canvas.resize(900,640);
    canvas.setAttribute(Qt::WA_DontShowOnScreen);
    canvas.show();
    const auto initial=request(engine,{{"op","new"},{"source","A=(0,0)\nB=(0,3)\nC=(4,3)\nD=(4,0)\np=polyline(A,B,C,D)"}});
    check(canvas.display(initial),"Missing path frame");
    const auto pts=points(initial);
    const auto a=location(canvas,pts["A"]), b=location(canvas,pts["B"]),c=location(canvas,pts["C"]),d=location(canvas,pts["D"]);
    auto click=[&](QPoint p) {QTest::mouseClick(&canvas,Qt::LeftButton,Qt::NoModifier,p);};
    QSignalSpy created(&canvas,&Canvas::pathCreated);
    canvas.setTool(Tool::CubicBezier);
    click(a);click(b);click(c);
    check(created.isEmpty(),"Incomplete Bezier committed");
    click(d);
    check(created.size()==1 && created.first()[0].toString()=="bezier" && created.first()[1].toJsonArray().size()==4,
          "Native cubic construction failed");
    const auto nodes=created.first()[1].toJsonArray();
    check(nodes[0].toObject()["name"]=="A" && nodes[3].toObject()["name"]=="D","Existing controls were not referenced");
    created.clear();
    canvas.setTool(Tool::Polyline);
    click(a);click(b);click(c);
    QTest::keyClick(&canvas,Qt::Key_Backspace);
    QTest::keyClick(&canvas,Qt::Key_Return);
    check(created.size()==1 && created.first()[1].toJsonArray().size()==2,"Path draft undo or Enter failed");
    created.clear();
    canvas.setTool(Tool::Polyline);
    click(a);click(b);
    QTest::keyClick(&canvas,Qt::Key_2);
    click(c);
    QTest::keyClick(&canvas,Qt::Key_Return);
    check(created.isEmpty(),"Mixed path committed incomplete quadratic");
    click(d);
    QTest::keyClick(&canvas,Qt::Key_Return);
    check(created.size()==1 && created.first()[0].toString()=="path" &&
          created.first()[1].toJsonArray()[1].toObject()["arity"]==1 &&
          created.first()[1].toJsonArray()[3].toObject()["arity"]==2,"Mixed native path gesture failed");
    created.clear();
    canvas.setTool(Tool::Polygon);
    click(a);click(b);
    QTest::keyClick(&canvas,Qt::Key_Return);
    check(created.isEmpty(),"Incomplete polygon committed");
    canvas.setTool(Tool::Select);
    QSignalSpy selection(&canvas,&Canvas::selected);
    click((a+d)/2);
    check(!selection.isEmpty() && selection.last()[0].toLongLong()==0,"Open path invented an invisible closing edge");
    click((b+c)/2);
    check(selection.last()[0].toLongLong()==initial["document"].toObject()["objects"].toObject()["p"].toObject()["id"].toInteger(),
          "Native path stroke could not be hit");
    const auto closed=request(engine,{{"op","setPath"},{"name","p"},{"definition","polygon(A,B,C,D)"}});
    check(closed["ok"].toBool() && canvas.display(closed),"Could not close path");
    const auto filled=request(engine,{{"op","style"},{"name","p"},{"fill","#d8eee8"}});
    check(filled["ok"].toBool() && canvas.display(filled),"Closed-path fill frame rejected");
    click((a+c)/2);
    check(selection.last()[0].toLongLong()==initial["document"].toObject()["objects"].toObject()["p"].toObject()["id"].toInteger(),
          "Closed native path interior could not be hit");

    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    waitIdle(studio);
    auto *panel=studio.findChild<Inspector*>();
    auto *source=panel->source;
    auto *view=studio.findChild<Canvas*>();
    auto run=[&](const char *name){
        auto *action=studio.findChild<QAction*>(name);
        check(action && action->isEnabled(),"Path command unavailable");
        action->trigger();waitIdle(studio);
    };
    run("polyline");
    const auto p0=view->toWidget({300,280}).toPoint(), p1=view->toWidget({420,180}).toPoint(),p2=view->toWidget({550,300}).toPoint();
    for(auto p:{p0,p1,p2}) QTest::mouseClick(view,Qt::LeftButton,Qt::NoModifier,p);
    check(source->sourceText().isEmpty(),"Draft created partial document");
    QTest::keyClick(view,Qt::Key_Return);
    waitIdle(studio);
    check(source->sourceText().contains("path = polyline(N, N1, N2)") && objectCount(panel->objects)==4,
          "Canvas-created path did not commit one native document transaction");
    check(panel->selectedNames()==QStringList{"path"},"New path not selected");
    auto *node=objectItem(panel->objects,"N");
    check(node!=nullptr,"New control not a native point");
    const auto createdSource=source->sourceText();
    run("undo");
    check(source->sourceText().isEmpty() && objectCount(panel->objects)==0,"Path controls did not undo atomically");
    run("redo");
    check(source->sourceText()==createdSource,"Native path redo failed");
    run("select");
    panel->select(objectItem(panel->objects,"path")->data(0,Qt::UserRole).toLongLong());
    const auto grab=view->toWidget({360,230});
    mouse(view,QEvent::MouseButtonPress,grab);
    mouse(view,QEvent::MouseMove,grab+QPointF(24,14));
    mouse(view,QEvent::MouseButtonRelease,grab+QPointF(24,14));
    waitIdle(studio);
    check(source->sourceText()!=createdSource,"Dragging a path body did not move its controls");
    run("undo");
    check(source->sourceText()==createdSource,"Path-body movement did not undo");
    panel->select(objectItem(panel->objects,"path")->data(0,Qt::UserRole).toLongLong());
    auto *edit=panel->findChild<QPushButton*>("curveEdit");
    check(edit && edit->isVisible(),"Path editor not available");
    edit->click();
    auto *dialog=panel->findChild<QDialog*>("pathEditDialog");
    check(dialog && dialog->isVisible(),"Path editor failed to open");
    auto *table=dialog->findChild<QTableWidget*>("pathSegments");
    check(table && table->rowCount()==2,"Path segment list incorrect");
    const auto screenshots=qEnvironmentVariable("GRAPHTYPE_PATH_SCREENSHOT");
    if(!screenshots.isEmpty())check(dialog->grab().save(screenshots+"-edit.png"),"Path dialog screenshot failed");
    qobject_cast<QComboBox*>(table->cellWidget(0,0))->setCurrentIndex(2);
    qobject_cast<QComboBox*>(table->cellWidget(0,1))->setCurrentText("N1");
    qobject_cast<QComboBox*>(table->cellWidget(0,2))->setCurrentText("N2");
    qobject_cast<QComboBox*>(table->cellWidget(0,3))->setCurrentText("N");
    dialog->findChild<QCheckBox*>("pathClosed")->setChecked(true);
    dialog->findChild<QPushButton*>("pathApply")->click();
    waitIdle(studio);
    check(source->sourceText().contains("path(N, cubic(N1, N2, N), line(N2), close)"),"Topology edit not committed");
    const auto revised=source->sourceText();
    QTemporaryDir folder;
    check(folder.isValid(),"Path test directory unavailable");
    const auto file=folder.filePath("paths.gtype");
    const auto svg=folder.filePath("paths.svg");
    auto fileOp=[&](auto action,const QString &name){
        std::optional<bool> done;
        (studio.*action)(name,[&](bool ok){done=ok;});
        waitFor([&]{return done.has_value();},"Path file operation did not finish");
        return *done;
    };
    check(fileOp(&Studio::saveFile,file) && fileOp(&Studio::openFile,file) &&
          source->sourceText()==revised && objectCount(panel->objects)==4,"Native path re-open failed");
    std::optional<bool> exported;
    studio.exportFile(svg,"svg",[&](bool ok){exported=ok;});
    waitFor([&]{return exported.has_value();},"Path export did not finish");
    check(*exported,"Native path SVG export failed");
    QFile bytes(svg);check(bytes.open(QIODevice::ReadOnly),"Path SVG missing");
    check(bytes.readAll().contains("fill-rule=\"nonzero\""),"SVG did not contain native nonzero path");
    run("polyline");
    QTest::mouseClick(view,Qt::LeftButton,Qt::NoModifier,view->toWidget({180,440}).toPoint());
    QTest::keyClick(view,Qt::Key_2);
    QTest::mouseClick(view,Qt::LeftButton,Qt::NoModifier,view->toWidget({230,370}).toPoint());
    QTest::mouseClick(view,Qt::LeftButton,Qt::NoModifier,view->toWidget({310,440}).toPoint());
    QTest::keyClick(view,Qt::Key_Return);
    waitIdle(studio);
    check(source->sourceText().contains("path1 = path(") && source->sourceText().contains("quad("),
          "Direct mixed path did not enter the document");
    run("select");
    if(!screenshots.isEmpty())check(view->grab().save(screenshots+"-canvas.png"),"Path canvas screenshot failed");
}
