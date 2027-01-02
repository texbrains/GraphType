#include "test_helpers.h"
#include "canvas/snapping.h"
#include "inspector.h"

#include <QAction>
#include <QImage>
#include <QMouseEvent>
#include <QToolButton>
#include <QSettings>
#include <QTemporaryDir>
#include <cmath>

namespace {
void click(Canvas &canvas,QPointF at,Qt::KeyboardModifiers modifiers=Qt::NoModifier) {
    for(auto type:{QEvent::MouseButtonPress,QEvent::MouseButtonRelease}) {
        QMouseEvent event(type,at,canvas.mapToGlobal(at),Qt::LeftButton,
                          type==QEvent::MouseButtonPress?Qt::LeftButton:Qt::NoButton,modifiers);
        QApplication::sendEvent(&canvas,&event);
    }
}
bool near(QPointF a,QPointF b) {return QLineF(a,b).length()<1e-6;}
}

void checkSnapping() {
    using enum Snap::Kind;
    Snap::Options opt;
    opt.viewport={0,0,600,400};opt.grid=false;opt.guides=false;
    Snap::Targets targets;
    targets.anchors={{QPointF(100,100),Point}};
    auto result=Snap::resolve({106,103},targets,opt);
    check(result.kind==Point && near(result.position,{100,100}),"Point snap outside screen tolerance");
    check(Snap::resolve({112,100},targets,opt,result).kind==Point,"Snap hysteresis was lost");
    check(Snap::resolve({116,100},targets,opt,result).kind==None,"Snap hysteresis did not release");
    targets.anchors.clear();
    targets.curves={{Snap::Curve::Line,{20,100},{40,100},0.},
                    {Snap::Curve::Segment,{100,60},{100,140},0.}};
    result=Snap::resolve({104,104},targets,opt);
    check(result.kind==Intersection && near(result.position,{100,100}),"Infinite and finite intersection snap failed");
    targets.curves[1].b={100,80};
    result=Snap::resolve({104,104},targets,opt);
    check(result.kind==Projection && near(result.position,{104,100}),"Incorrect snap to extension of finite segment");
    targets.curves={{Snap::Curve::Circle,{200,200},{},50.},
                    {Snap::Curve::Line,{200,100},{200,300},0.}};
    result=Snap::resolve({204,146},targets,opt);
    check(result.kind==Intersection && near(result.position,{200,150}),"Circle and line intersection snap failed");
    targets.curves={{Snap::Curve::Circle,{200,200},{},50.},
                    {Snap::Curve::Circle,{260,200},{},50.}};
    result=Snap::resolve({232,157},targets,opt);
    check(result.kind==Intersection && near(result.position,{230,160}),"Circle-circle snap failed");
    targets.curves.removeLast();
    result=Snap::resolve({252,200},targets,opt);
    check(result.kind==Projection && near(result.position,{250,200}),"Circle projection snap failed");

    opt.geometry=false;opt.guides=true;
    targets.anchors={{QPointF(120,300),Point},{QPointF(400,80),Point}};
    result=Snap::resolve({124,84},targets,opt);
    check(result.kind==Guide && result.guideX && result.guideY && near(result.position,{120,80}),
          "Independent horizontal/vertical guides failed");
    opt.guides=false;opt.grid=true;opt.gridOrigin={50,50};opt.gridSpacing=25;
    result=Snap::resolve({97,102},targets,opt);
    check(result.kind==Grid && near(result.position,{100,100}),"World-origin grid snap failed");

    // Real Qt drawing surface: fixed world grid, transient point creation,
    // Alt bypass and visual grid do not change the committed scene.
    Canvas canvas(nullptr);canvas.setAttribute(Qt::WA_DontShowOnScreen);canvas.resize(940,680);canvas.show();
    Session engine;
    const auto blank=request(engine,{{"op","inspect"}});
    check(blank["ok"].toBool()&&canvas.display(blank),"Missing scene for grid test");
    const auto old=canvas.grab().toImage();
    Canvas::SnapSettings settings;
    settings.gridVisible=true;settings.enabled=true;settings.toGeometry=false;settings.guides=false;settings.spacing=1.;
    canvas.setSnapSettings(settings);
    check(canvas.gridWorldSpacing()==1.&&canvas.grab().toImage()!=old,"World grid is not visible");
    canvas.setTool(Canvas::Tool::Point);
    QJsonArray created;
    QObject::connect(&canvas,&Canvas::drawingCreated,&canvas,[&](const QString &,const QJsonArray &nodes,const QJsonArray &){
        created=nodes.first().toObject()["position"].toArray();canvas.drawingResult(true);
    });
    const auto scale=blank["scale"].toDouble();
    const auto grid=canvas.toWidget({450+scale,320-scale*2});
    click(canvas,grid+QPointF(4,3));
    check(created==QJsonArray{1,2},"Point creation did not snap to exact world grid");
    click(canvas,grid+QPointF(4,3),Qt::AltModifier);
    check(created!=QJsonArray{1,2}&&!created.isEmpty(),"Alt did not temporarily bypass snapping");
    check(request(engine,{{"op","inspect"}})["document"]==blank["document"],
          "Grid or transient snapping unexpectedly edited the engine");

    // Studio integration: drag a free point near a different static point.
    // Upstream/downstream moving geometry must not attract the drag.
    Studio studio;studio.setAttribute(Qt::WA_DontShowOnScreen);studio.resize(1200,800);studio.show();waitIdle(studio);
    auto *editor=studio.findChild<QPlainTextEdit *>();
    auto *view=studio.findChild<Canvas *>();
    auto *panel=studio.findChild<Inspector *>();
    const QString source="A=(0,0)\nB=(2,2)\nC=(4,0)\nM=midpoint(A,C)\ns=segment(A,C)";
    editor->setPlainText(source);ctrlEnter(editor);waitIdle(studio);
    auto *control=studio.findChild<QToolButton *>("snapControl");
    check(control,"Missing snap control button");
    check(control->menu(),"Missing snap control menu");
    check(studio.findChild<QAction *>("snapEnabled"),"Missing snap master action");
    Canvas::SnapSettings objectSnap;objectSnap.enabled=true;objectSnap.toGrid=false;objectSnap.guides=false;
    view->setSnapSettings(objectSnap);
    Session reference;const auto frame=request(reference,{{"op","apply"},{"source",source}});
    const auto pointsByName=points(frame);
    const auto a=location(*view,pointsByName["A"]),b=location(*view,pointsByName["B"]);
    const auto id=objectItem(panel->objects,"A")->data(0,Qt::UserRole).toLongLong();
    const auto affected=panel->motionAffected({id});
    check(affected.contains(objectItem(panel->objects,"M")->data(0,Qt::UserRole).toLongLong())
          && !affected.contains(objectItem(panel->objects,"B")->data(0,Qt::UserRole).toLongLong()),
          "Snap resolver failed to exclude moving descendants only");
    mouse(view,QEvent::MouseButtonPress,a);
    mouse(view,QEvent::MouseMove,b+QPoint(4,3));
    mouse(view,QEvent::MouseButtonRelease,b+QPoint(4,3));
    waitIdle(studio);
    const auto after=request(reference,{{"op","apply"},{"source",editor->toPlainText()}});
    const auto moved=points(after);
    check(std::abs(moved["A"]["x"].toDouble()-2.)<1e-9 && std::abs(moved["A"]["y"].toDouble()-2.)<1e-9
          && editor->toPlainText().contains("M=midpoint(A,C)"),"Drag did not snap to a static free point");
    studio.findChild<QAction *>("undo")->trigger();waitIdle(studio);
    check(editor->toPlainText()==source,"Snapped drag did not undo atomically");
}
