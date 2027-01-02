#include "test_helpers.h"

#include <QMenu>
#include "inspector.h"
#include "editor/source_editor.h"
#include <QComboBox>
#include <QDialogButtonBox>
#include <QLineEdit>
#include <QListWidget>
#include <QMessageBox>
#include <QTableWidget>
#include <QCheckBox>
#include <QDialog>
#include <QJsonDocument>
#include <QInputDialog>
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
    QSignalSpy added(&canvas, &Canvas::drawingCreated);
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
        check(added.size()==1,"Construction did not submit exactly once");
        const auto args=added.first();
        const auto objects=initial["document"].toObject()["objects"].toObject();
        QStringList names;
        for(auto p:args[1].toJsonArray()) {
            const auto id=p.toObject()["id"].toInteger();
            for(auto it=objects.begin();it!=objects.end();++it)
                if(it.value().toObject()["id"].toInteger()==id)names<<it.key();
        }
        if(args[3].toInt()>1)names<<QString::number(args[3].toInt());
        const auto actual=args[0].toString()+"("+names.join(", ")+")";
        if(actual!=expected)qFatal("Expected %s, got %s",qPrintable(expected),qPrintable(actual));
        QJsonObject edit{{"op","draw"},{"mode",args[0].toString()},{"points",args[1].toJsonArray()},{"arities",args[2].toJsonArray()}};
        if(args[3].toInt())edit["branch"]=args[3].toInt();
        const auto preview=request(engine,{{"op","drawPreview"},{"revision",initial["revision"]},{"edit",edit}});
        check(preview["ok"].toBool()&&!preview["ghost"].toObject().isEmpty()&&!preview.contains("serial"),"Construction did not have a native isolated preview");
        added.clear();
    };
    QSignalSpy drawn(&canvas,&Canvas::drawingCreated);
    canvas.setTool(Tool::Line);
    click(b);check(drawn.isEmpty(),"First line pick committed");
    click(c);
    check(drawn.size()==1 && drawn.first()[0]=="line" &&
          drawn.first()[1].toJsonArray()[0].toObject()["id"]==initial["document"].toObject()["objects"].toObject()["B"].toObject()["id"] &&
          drawn.first()[1].toJsonArray()[1].toObject()["id"]==initial["document"].toObject()["objects"].toObject()["C"].toObject()["id"],"Existing line points not reused");
    added.clear();
    construct(Tool::Intersect, {line, circle}, "intersect(l, c, 2)", Qt::ShiftModifier);
    construct(Tool::Foot, {p, edge}, "foot(P, s)");
    construct(Tool::Foot, {edge,p}, "foot(s, P)");
    construct(Tool::Midpoint,{edge},"midpoint(s)");
    construct(Tool::Triangle,{a,b,c},"triangle(A, B, C)");
    construct(Tool::PerpendicularBisector,{edge},"perpendicularbisector(s)");
    construct(Tool::Parallel, {c, edge}, "parallel(C, s)");
    construct(Tool::Perpendicular, {b, line}, "perpendicular(B, l)");
    construct(Tool::Bisector, {b, a, c}, "bisector(B, A, C)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l)");
    construct(Tool::LineBisector, {edge, line}, "linebisector(s, l, 2)", Qt::ShiftModifier);
    construct(Tool::Tangent, {p, circle}, "tangent(P, c, 2)", Qt::ShiftModifier);
    construct(Tool::Tangent, {circle,p}, "tangent(c, P)");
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
    QSignalSpy created(&canvas,&Canvas::drawingCreated);
    canvas.setTool(Tool::CubicBezier);
    click(a);click(b);click(c);
    check(created.isEmpty(),"Incomplete Bezier committed");
    click(d);
    check(created.size()==1 && created.first()[0].toString()=="bezier" && created.first()[1].toJsonArray().size()==4,
          "Native cubic construction failed");
    const auto nodes=created.first()[1].toJsonArray();
    check(nodes[0].toObject()["id"]==initial["document"].toObject()["objects"].toObject()["A"].toObject()["id"] && nodes[3].toObject()["id"]==initial["document"].toObject()["objects"].toObject()["D"].toObject()["id"],"Existing controls were not referenced");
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
          created.first()[2].toJsonArray()==QJsonArray{1,2},"Mixed native path gesture failed");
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

void checkDirectDrawing(){
    using Tool=Canvas::Tool;
    Studio studio;studio.setAttribute(Qt::WA_DontShowOnScreen);studio.resize(1100,760);studio.show();waitIdle(studio);
    auto *view=studio.findChild<Canvas*>();
    auto *panel=studio.findChild<Inspector*>();
    auto *source=panel->source;
    auto run=[&](const char *name){
        auto *action=studio.findChild<QAction*>(name);
        check(action&&action->isEnabled(),"Direct drawing command unavailable");
        action->trigger();waitIdle(studio);
    };
    auto click=[&](QPointF p){mouse(view,QEvent::MouseButtonPress,p);mouse(view,QEvent::MouseButtonRelease,p);waitIdle(studio);};
    const auto a=view->toWidget({260,220}),b=view->toWidget({440,350}),c=view->toWidget({570,210});
    Canvas::SnapSettings snap;snap.enabled=false;view->setSnapSettings(snap);
    run("segment");
    const auto blank=view->grab().toImage();
    click(a);
    mouse(view,QEvent::MouseMove,b);
    check(source->sourceText().isEmpty()&&objectCount(panel->objects)==0&&view->grab().toImage()!=blank,
          "First pick must show a preview but must not edit the document");
    const auto screenshot=qEnvironmentVariable("GRAPHTYPE_DRAW_SCREENSHOT");
    if(!screenshot.isEmpty())check(view->grab().save(screenshot+"-preview.png"),"Direct preview screenshot failed");
    click(b);
    const auto segment=source->sourceText();
    check(segment.contains("s = segment(N, N1)")&&objectCount(panel->objects)==3&&panel->selectedNames()==QStringList{"s"},
          "Direct segment did not create and select a native construction");
    run("undo");
    check(source->sourceText().isEmpty()&&objectCount(panel->objects)==0,"Undo left a helper");
    run("segment");
    mouse(view,QEvent::MouseButtonPress,a);
    mouse(view,QEvent::MouseMove,b);
    check(source->sourceText().isEmpty(),"Drag preview committed early");
    mouse(view,QEvent::MouseButtonRelease,b);waitIdle(studio);
    check(source->sourceText()==segment,"Click and drag did not create the same source");
    run("undo");
    run("circle");
    mouse(view,QEvent::MouseButtonPress,a);mouse(view,QEvent::MouseMove,b);
    mouse(view,QEvent::MouseButtonRelease,b);waitIdle(studio);
    check(source->sourceText().contains("c = circle(N, N1)")&&objectCount(panel->objects)==3,"Direct circle drag failed");
    run("undo");
    // Cancellation and Backspace should never add source or undo history.
    run("segment");
    for(int i=0;i<100;++i) {click(a);QTest::keyClick(view,Qt::Key_Backspace);}
    click(a);QTest::keyClick(view,Qt::Key_Escape);waitIdle(studio);
    check(source->sourceText().isEmpty()&&objectCount(panel->objects)==0,"Cancelled gestures left objects");
    run("point");click(a);const auto one=source->sourceText();
    click(a);check(source->sourceText()==one&&objectCount(panel->objects)==1,"Point tool duplicated an existing point");
    run("arrow");click(a);click(b);
    check(source->sourceText().contains("v = arrow(A, N)")&&objectCount(panel->objects)==3,"Mixed reused/free arrow failed");
    // Only the selected arrow exposes N as a hidden handle. Line should
    // reuse it rather than materialize another coincident free point.
    run("line");click(b);click(c);
    check(source->sourceText().contains("l = line(N, N1)")&&objectCount(panel->objects)==5,"Hidden control was not reused");
    run("undo");run("undo");run("undo");
    check(source->sourceText().isEmpty(),"Three undos did not remove all created objects");
    run("polygon");click(a);click(b);click(c);click(a);
    check(source->sourceText().contains("path = polygon(N, N1, N2)")&&objectCount(panel->objects)==4,"Clicking start did not close polygon exactly once");
    run("undo");
    run("polyline");click(a);click(b);
    QTest::mouseDClick(view,Qt::LeftButton,Qt::NoModifier,c.toPoint());waitIdle(studio);
    check(source->sourceText().contains("path = polyline(N, N1, N2)")&&objectCount(panel->objects)==4,"Double click did not end path without duplicate");
    run("undo");
    run("segment");click(a);click(a);
    check(source->sourceText().isEmpty(),"Coincident inputs committed a degenerate segment");
    click(b);
    check(source->sourceText().contains("s = segment(N, N1)")&&objectCount(panel->objects)==3,"Rejected second input did not preserve the first");
    QTemporaryDir folder;check(folder.isValid(),"Direct drawing fixture directory unavailable");
    const auto file=folder.filePath("direct.gtype");
    auto fileOp=[&](auto action,const QString &name){
        std::optional<bool> done;
        (studio.*action)(name,[&](bool ok){done=ok;});
        waitFor([&]{return done.has_value();},"Direct drawing file operation timed out");
        return *done;
    };
    check(fileOp(&Studio::saveFile,file),"Direct drawing save failed");
    QFile saved(file);check(saved.open(QIODevice::ReadOnly),"Direct drawing document missing");
    const auto doc=QJsonDocument::fromJson(saved.readAll()).object();
    const auto objs=doc["objects"].toObject();
    check(objs["N"].toObject()["autoHelper"].toBool()&&objs["N1"].toObject()["hidden"].toBool()&&
        !objs["s"].toObject()["autoHelper"].toBool(),"Automatic helper provenance or visibility not saved");
    saved.close();
    const auto old=source->sourceText();
    check(fileOp(&Studio::openFile,file)&&source->sourceText()==old,"Direct drawing did not reopen");
    std::optional<bool> published;
    studio.exportFile(folder.filePath("direct.pdf"),"pdf",[&](bool ok){published=ok;});
    waitFor([&]{return published.has_value();},"Direct drawing publication timed out");
    check(*published,"Direct drawing failed PDF publication");
    // Candidate cycling in a deliberately overlapping scene; no picking via
    // invisible points unless exposed as an explicit input handle.
    Canvas candidate(nullptr);candidate.setAttribute(Qt::WA_DontShowOnScreen);candidate.resize(900,640);candidate.show();
    Session engine;
    const auto frame=request(engine,{{"op","new"},{"source","A=(0,0)\nB=(0,0)"}});
    check(candidate.display(frame),"Overlap candidate fixture failed");
    const auto pts=points(frame);
    const auto overlap=location(candidate,pts["A"]);
    QSignalSpy drawn(&candidate,&Canvas::drawingCreated);
    candidate.setTool(Tool::Segment);
    mouse(&candidate,QEvent::MouseMove,overlap);
    QTest::keyClick(&candidate,Qt::Key_Tab);
    mouse(&candidate,QEvent::MouseButtonPress,overlap);mouse(&candidate,QEvent::MouseButtonRelease,overlap);
    const auto end=overlap+QPoint(80,30);
    mouse(&candidate,QEvent::MouseButtonPress,end);mouse(&candidate,QEvent::MouseButtonRelease,end);
    check(drawn.size()==1 && drawn.first()[1].toJsonArray().first().toObject()["id"]==frame["document"].toObject()["objects"].toObject()["B"].toObject()["id"],
        "Tab did not select the alternative existing point");
}

void checkDirectConstruction1B(){
    Studio studio;studio.setAttribute(Qt::WA_DontShowOnScreen);studio.resize(1120,780);studio.show();waitIdle(studio);
    auto *view=studio.findChild<Canvas*>();
    auto *panel=studio.findChild<Inspector*>();
    auto *source=panel->source;
    auto run=[&](const char *name){
        auto *action=studio.findChild<QAction*>(name);
        check(action&&action->isEnabled(),"DU-1B command unavailable");
        action->trigger();waitIdle(studio);
    };
    const auto a=view->toWidget({220,370}),b=view->toWidget({430,370}),c=view->toWidget({220,160});
    auto click=[&](QPointF p){mouse(view,QEvent::MouseButtonPress,p);mouse(view,QEvent::MouseButtonRelease,p);waitIdle(studio);};
    QSignalSpy queries(view,&Canvas::drawingPreviewRequested);
    run("triangle");click(a);click(b);
    QSignalSpy previewApplied(view,&Canvas::toolChanged);
    mouse(view,QEvent::MouseMove,c);
    waitFor([&]{return !queries.isEmpty();},"Native triangle preview not requested");
    waitFor([&]{return !previewApplied.isEmpty();},"Native triangle preview did not return");
    QApplication::processEvents();
    check(source->sourceText().isEmpty(),"Preview consumed a document edit");
    const auto shot=qEnvironmentVariable("GRAPHTYPE_DU1B_SCREENSHOT");
    if(!shot.isEmpty())check(view->grab().save(shot+"-triangle.png"),"Triangle preview screenshot failed");
    click(c);
    check(source->sourceText().contains("tri = triangle(N, N1, N2)")&&objectCount(panel->objects)==4,"Direct triangle failed");
    const auto triangle=source->sourceText();
    // A side of the actual triangle is a selectable reference, even though
    // the document has no separate line segment yet.
    run("foot");click((a+b)/2.);mouse(view,QEvent::MouseMove,c);
    click(c);
    check(source->sourceText().contains("s = segment(N, N1)")&&source->sourceText().contains("H = foot(N2, s)"),
        "Line-first triangle side foot did not use its true endpoint identities");
    run("undo");check(source->sourceText()==triangle,"Foot and supporting side did not undo together");
    // Select a shared vertex through two native side candidates.
    run("rightangle");click((a+c)/2.);click((a+b)/2.);
    check(source->sourceText().contains("rightangle(N2, N, N1)"),"Two triangle sides did not share the correct vertex");
    run("undo");check(source->sourceText()==triangle,"Angle should not allocate unused sides");
    run("incircle");click((b+c)/2.);
    check(source->sourceText().contains("incircle(N, N1, N2)"),"Triangle-based incircle failed");
    run("undo");
    run("circumcircle");click((b+c)/2.);
    check(source->sourceText().contains("circumcircle(N, N1, N2)"),"Triangle-based circumcircle failed");
    run("undo");
    run("measureDrawing");click((a+b)/2.);
    check(source->sourceText().contains("measure(tri)"),"Triangle measurement did not default to area");
    run("undo");
    run("formula");click(view->toWidget({650,250}));
    auto *input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
    check(input&&input->objectName()=="formulaInput","Empty-space formula dialog did not open");
    input->reject();waitIdle(studio);
    check(source->sourceText()==triangle,"Cancelled free formula left a hidden anchor");
    click(view->toWidget({650,250}));
    input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
    check(input,"Free formula could not be restarted");
    input->setTextValue("x^2");input->accept();waitIdle(studio);
    check(source->sourceText().contains("formula(N3, \"x^2\")"),"Free formula was not anchored atomically");
    run("undo");check(source->sourceText()==triangle,"Free formula undo left its anchor");
    run("formula");click((a+b)/2.);
    input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
    check(input,"Triangle side formula did not open");
    input->setTextValue("a+b");input->accept();waitIdle(studio);
    check(source->sourceText().contains("note = formula(s, \"a+b\")"),"Triangle side annotation did not create native edge anchor");
    run("undo");check(source->sourceText()==triangle,"Triangle side formula left a helper after undo");
    run("text");click(view->toWidget({655,420}));
    input=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());
    check(input&&input->testOption(QInputDialog::UsePlainTextEditForTextInput),"Free text did not offer multiline editor");
    input->setTextValue("Text $x$\nsecond");input->accept();waitIdle(studio);
    check(source->sourceText().contains("text(N3, \"Text $x$\\nsecond\")"),"Free text did not enter native document");
    run("undo");check(source->sourceText()==triangle,"Free text undo left its anchor");
    run("distanceDrawing");
    click(view->toWidget({620,380}));click(view->toWidget({750,380}));
    check(source->sourceText().contains("measure(s)"),"Two-point distance failed");
    QTemporaryDir folder;
    const auto file=folder.filePath("du1b.gtype");
    const auto before=source->sourceText();
    std::optional<bool> done;
    studio.saveFile(file,[&](bool ok){done=ok;});waitFor([&]{return done.has_value();},"DU-1B save timeout");check(*done,"DU-1B save failed");
    done.reset();studio.openFile(file,[&](bool ok){done=ok;});waitFor([&]{return done.has_value();},"DU-1B open timeout");
    check(*done&&source->sourceText()==before,"DU-1B native reopen changed the drawing");
    done.reset();studio.exportFile(folder.filePath("du1b.pdf"),"pdf",[&](bool ok){done=ok;});
    waitFor([&]{return done.has_value();},"DU-1B export timeout");check(*done,"DU-1B publication failed");
}

void checkSelectionConstruction2(){
    Studio studio;studio.setAttribute(Qt::WA_DontShowOnScreen);studio.resize(1240,840);studio.show();waitIdle(studio);
    auto *view=studio.findChild<Canvas*>();auto *panel=studio.findChild<Inspector*>();auto *source=panel->source;
    auto action=[&](const QString &key){auto *a=studio.findChild<QAction*>(key);check(a,"DU-2 action missing");return a;};
    auto run=[&](const QString &key){auto *a=action(key);check(a->isEnabled(),"DU-2 action disabled");a->trigger();waitIdle(studio);};
    auto id=[&](const QString &name){return objectItem(panel->objects,name)->data(0,Qt::UserRole).toLongLong();};
    auto select=[&](const QString &name){panel->select(id(name));QApplication::processEvents();};
    auto apply=[&](const QString &text){source->setPlainText(text);run("apply");};
    apply("A=(0,0)\nB=(4,0)\nC=(0,3)\ns=segment(A,B)\ntri=triangle(A,B,C)\nc=circle(A,B)\nd=circle(B,A)");
    const auto initial=source->sourceText();
    select("s");
    const auto shot=qEnvironmentVariable("GRAPHTYPE_DU2_SCREENSHOT");
    if(!shot.isEmpty())check(studio.grab().save(shot+"-selected.png"),"Selection screenshot failed");
    auto *quick=studio.findChild<QToolButton*>("selectionQuick0");
    check(quick&&quick->isVisible()&&quick->defaultAction()==action("selected_midpoint"),"Segment midpoint is not first quick action");
    QTest::mouseClick(quick,Qt::LeftButton);waitIdle(studio);
    check(source->sourceText().contains("M = midpoint(A, B)"),"Selected midpoint did not use actual segment endpoints");
    run("undo");select("tri");
    check(quick->defaultAction()==action("selected_incircle"),"Triangle quick action missing incircle");
    QTest::mouseClick(quick,Qt::LeftButton);waitIdle(studio);check(source->sourceText().contains("ci = incircle(A, B, C)"),"Selected incircle failed");
    run("undo");
    panel->selectMany({id("A"),id("B"),id("s")},id("A"));
    check(!action("selected_midpoint")->isVisible()&&!action("selected_segment")->isVisible(),"Mixed selection silently discarded a role");
    panel->selectMany({id("A"),id("B"),id("C")},id("B"));
    action("selected_angle")->trigger();
    auto *role=qobject_cast<QInputDialog*>(QApplication::activeModalWidget());check(role&&role->objectName()=="selectionRoleInput","Angle vertex was inferred rather than requested");
    role->setTextValue("B");role->accept();waitIdle(studio);
    check(source->sourceText().contains("angle(A, B, C)"),"Explicit vertex did not control angle");run("undo");
    select("s");run("selected_perpendicular");
    // Partial selected reference supplies only its own role. Complete on canvas.
    const auto pos=view->toWidget({570,250});mouse(view,QEvent::MouseButtonPress,pos);mouse(view,QEvent::MouseButtonRelease,pos);waitIdle(studio);
    check(source->sourceText().contains("perpendicular("),"Selected reference did not seed the point step");run("undo");
    select("c");run("selected_center");check(panel->selectedId()==id("A"),"Circle center should locate existing input instead of duplicate");
    select("s");run("selected_pointon");
    auto *param=studio.findChild<QDialog*>("selectionParameterInput");check(param&&param->isVisible(),"Selected curve parameter dialog missing");
    auto *field=param->findChild<QLineEdit*>("selectionParameter0");check(field,"Curve parameter missing");field->setText("0.5");
    auto *buttons=param->findChild<QDialogButtonBox*>();QTest::mouseClick(buttons->button(QDialogButtonBox::Ok),Qt::LeftButton);waitIdle(studio);
    check(source->sourceText().contains("pointon(s, 0.5)"),"Selected parameter construction failed");run("undo");
    panel->selectMany({id("c"),id("d")},id("d"));run("selected_union");check(source->sourceText().contains("union(c, d)"),"Selected region union failed");run("undo");
    select("s");run("dependents");
    auto *picker=studio.findChild<QDialog*>("dependentObjects");check(picker&&picker->isVisible(),"Upstream navigation missing");
    auto *results=picker->findChild<QListWidget*>("results");check(results&&results->count()==2,"Upstream picker did not list both actual endpoints");picker->reject();waitIdle(studio);
    // Starting a normal tool still ignores the auto-selected previous result.
    run("segment");auto a=view->toWidget({615,320}),b=view->toWidget({765,400});
    mouse(view,QEvent::MouseButtonPress,a);mouse(view,QEvent::MouseButtonRelease,a);waitIdle(studio);
    mouse(view,QEvent::MouseButtonPress,b);mouse(view,QEvent::MouseButtonRelease,b);waitIdle(studio);
    check(source->sourceText().contains("s1 = segment(N, N1)"),"Selection was accidentally consumed by fresh toolbar gesture");
    const auto beforeDelete=source->sourceText();select("s1");run("deleteObject");
    check(source->sourceText().trimmed()==initial.trimmed(),"Delete left automatic free points or removed a user object");run("undo");
    check(source->sourceText()==beforeDelete,"Undo did not restore graphic and endpoints together");
    auto *filter=panel->findChild<QComboBox*>("objectRoleFilter");filter->setCurrentIndex(1);
    check(!objectItem(panel->objects,"N")->isHidden()&&objectItem(panel->objects,"A")->isHidden(),"Helper role filter did not distinguish provenance");
    select("N");run("selected_keepHelper");
    check(!panel->isHelper(id("N"))&&!objectItem(panel->objects,"N")->isHidden(),"Promotion lost selection or retained auto provenance");
    select("s1");run("deleteObject");
    check(source->sourceText().contains("N = (")&&!source->sourceText().contains("N1 = ("),"Selective reclaim failed to protect promoted point");
    run("undo");
    // Source edit intentionally leaves an unrelated orphan; show explicit cleanup preview.
    auto edited=source->sourceText();edited.replace("s1 = segment(N, N1)","");apply(edited);
    action("cleanupHelpers")->trigger();
    waitFor([]{return QApplication::activeModalWidget()!=nullptr;},"Cleanup preview dialog missing");
    auto *box=qobject_cast<QMessageBox*>(QApplication::activeModalWidget());check(box&&box->objectName()=="cleanupHelperConfirmation"&&box->detailedText()=="N1","Cleanup preview did not list exactly the orphan helper");
    QTest::mouseClick(box->button(QMessageBox::Cancel),Qt::LeftButton);waitIdle(studio);check(source->sourceText().contains("N1 = ("),"Cancelling cleanup changed source");
    action("cleanupHelpers")->trigger();waitFor([]{return QApplication::activeModalWidget()!=nullptr;},"Cleanup confirmation missing");box=qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
    QTest::mouseClick(box->button(QMessageBox::Ok),Qt::LeftButton);waitIdle(studio);
    check(!source->sourceText().contains("N1 = (")&&source->sourceText().contains("N = ("),"Confirmed cleanup removed wrong points");
    run("undo");check(source->sourceText().contains("N1 = ("),"Cleanup undo missing orphan");
}
