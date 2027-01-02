#include "canvas.h"
#include "paper_chrome.h"

#include <QPainter>
#include <cmath>
#include <algorithm>
#include <numbers>

bool Canvas::geometricTool(Tool mode) {
    return mode!=Tool::Select && mode!=Tool::Point && !twoPointTool(mode) && !pathTool(mode);
}

Canvas::DrawingRole Canvas::drawingRole(const Fragment &p) {
    if(p.layer==2)return DrawingRole::Point;
    if(p.layer==3)return DrawingRole::Other;
    if(p.kind=="segment"||p.kind=="arrow")return DrawingRole::Edge;
    if(p.infinite)return DrawingRole::Line;
    if(p.kind=="circle"||p.kind=="incircle"||p.kind=="circumcircle")return DrawingRole::Circle;
    if(p.kind=="triangle")return DrawingRole::Triangle;
    if(p.kind=="angle"||p.kind=="rightangle")return DrawingRole::Angle;
    return DrawingRole::Other;
}

bool Canvas::drawingRoleAllowed(DrawingRole role) const {
    using R=DrawingRole;
    const bool start=drawing.nodes.isEmpty();
    const auto first=start?R::Other:drawing.nodes.first().role;
    const bool axis=role==R::Edge||role==R::Line;
    switch(tool) {
    case Tool::Select:return true;
    case Tool::Midpoint:case Tool::PerpendicularBisector:
        return role==R::Point || (start&&role==R::Edge);
    case Tool::Foot:case Tool::Parallel:case Tool::Perpendicular:
        return start?(role==R::Point||axis):first==R::Point?axis:role==R::Point;
    case Tool::Tangent:
        return start?(role==R::Point||role==R::Circle):first==R::Point?role==R::Circle:role==R::Point;
    case Tool::Intersect:return axis||role==R::Circle;
    case Tool::LineBisector:return axis;
    case Tool::Angle:case Tool::RightAngle:case Tool::Bisector:
        return start?(role==R::Point||role==R::Edge):role==first;
    case Tool::Incircle:case Tool::Circumcircle:
        return role==R::Point || (start&&role==R::Triangle);
    case Tool::Ticks:case Tool::ParallelMark:return role==R::Edge;
    case Tool::Measure:
        return role==R::Point||role==R::Edge||role==R::Circle||role==R::Angle||role==R::Triangle;
    case Tool::Formula:case Tool::Text:return role==R::Point||role==R::Edge;
    default:return role==R::Point;
    }
}

bool Canvas::drawingComplete(const QList<DrawingNode> &nodes) const {
    if(nodes.isEmpty())return false;
    const auto role=nodes.first().role;
    const auto count=nodes.size();
    switch(tool){
    case Tool::Point:case Tool::Formula:case Tool::Text:case Tool::Measure:case Tool::Ticks:case Tool::ParallelMark:return count==1;
    case Tool::Midpoint:case Tool::PerpendicularBisector:return count==(role==DrawingRole::Edge?1:2);
    case Tool::Angle:case Tool::RightAngle:case Tool::Bisector:return count==(role==DrawingRole::Edge?2:3);
    case Tool::Incircle:case Tool::Circumcircle:return count==(role==DrawingRole::Triangle?1:3);
    case Tool::Triangle:case Tool::QuadraticBezier:return count==3;
    case Tool::CubicBezier:return count==4;
    case Tool::Polyline:case Tool::Polygon:case Tool::Select:return false;
    default:return count==2;
    }
}

QString Canvas::drawingMode() const {
    using enum Tool;
    switch(tool) {
    case Point:return "point";
    case Segment:return "segment";
    case Line:return "line";
    case Arrow:return "arrow";
    case Circle:return "circle";
    case Triangle:return "triangle";
    case Midpoint:return "midpoint";
    case PerpendicularBisector:return "perpendicularbisector";
    case Foot:return "foot";
    case Parallel:return "parallel";
    case Perpendicular:return "perpendicular";
    case Intersect:return "intersect";
    case Tangent:return "tangent";
    case Bisector:return "bisector";
    case LineBisector:return "linebisector";
    case Angle:return "angle";
    case RightAngle:return "rightangle";
    case Ticks:return "ticks";
    case ParallelMark:return "parallelmark";
    case Incircle:return "incircle";
    case Circumcircle:return "circumcircle";
    case Measure:return "measure";
    case Distance:return "distance";
    case Formula:return "formula";
    case Text:return "text";
    case Polyline:case Polygon:{
        const bool mixed=std::ranges::any_of(drawing.arities,[](int a){return a!=1;});
        return tool==Polygon?(mixed?"closedpath":"polygon"):(mixed?"path":"polyline");
    }
    case QuadraticBezier:case CubicBezier:return "bezier";
    case Select:return {};
    }
    Q_UNREACHABLE();
}

int Canvas::drawingBranch() const {
    const bool marks=tool==Tool::Ticks||tool==Tool::ParallelMark;
    if(!marks && tool!=Tool::Intersect && tool!=Tool::Tangent && tool!=Tool::LineBisector)return 0;
    if(marks && drawing.mods.testFlag(Qt::ControlModifier))return 3;
    return drawing.mods.testFlag(Qt::ShiftModifier)?2:1;
}

QJsonObject Canvas::drawingCommand(const QList<DrawingNode> &nodes) const {
    QJsonArray points,arities;
    for(const auto &n:nodes){
        if(n.draftIndex>=0)points.append(QJsonObject{{"draftIndex",n.draftIndex}});
        else if(n.id){ QJsonObject input{{"id",n.id}};if(n.side>=0)input["side"]=n.side;points.append(input); }
        else points.append(QJsonObject{{"position",QJsonArray{n.world.x(),n.world.y()}}});
    }
    const auto mode=drawingMode();
    if(mode=="path"||mode=="closedpath")for(int arity:drawing.arities)arities.append(arity);
    QJsonObject command{{"op","draw"},{"mode",mode},{"points",points},{"arities",arities}};
    if(const int b=drawingBranch();b)command["branch"]=b;
    return command;
}

void Canvas::invalidateDrawingPreview() {
    const bool hadIssue=!drawing.previewIssue.isEmpty();
    ++drawingPreviewToken;
    drawingPreviewTimer.stop();
    drawing.previewRequest={};
    drawing.ghost={};
    drawing.previewIssue.clear();
    emit drawingPreviewCancelled();
    if(hadIssue)emit toolChanged();
}

void Canvas::scheduleDrawingPreview() {
    if(!geometricTool(tool)||tool==Tool::Formula||tool==Tool::Text||drawing.awaiting)return;
    QList<DrawingNode> nodes=drawing.nodes;
    if(const auto *n=drawingHover();n)nodes.append(*n);
    if(!drawingComplete(nodes)) {
        if(!drawing.previewRequest.isEmpty()||!drawing.ghost.isEmpty()||!drawing.previewIssue.isEmpty())invalidateDrawingPreview();
        return;
    }
    const auto command=drawingCommand(nodes);
    if(command==drawing.previewRequest)return;
    const bool hadIssue=!drawing.previewIssue.isEmpty();
    ++drawingPreviewToken;
    drawing.previewRequest=command;
    drawing.ghost={};drawing.previewIssue.clear();
    if(hadIssue)emit toolChanged();
    // Rate-limited, latest-value-only; fast mouse movement cannot build an
    // unbounded queue of cloned math scenes.
    if(paintOrder.size()>512) drawingPreviewTimer.start(120);
    else if(!drawingPreviewTimer.isActive()) drawingPreviewTimer.start(45);
}

void Canvas::drawingPreviewResult(quint64 token,const QJsonObject &reply) {
    if(token!=drawingPreviewToken||drawing.awaiting||!geometricTool(tool))return;
    const auto old=drawingBounds();
    drawing.ghost=reply["ghost"].toObject();
    drawing.previewIssue=reply["ok"].toBool()?QString():reply["error"].toString();
    emit toolChanged();
    update(old|drawingBounds());
}

void Canvas::paintConstructionPreview(QPainter &painter) const {
    const auto kind=drawing.ghost["kind"].toString();
    const auto values=drawing.ghost["points"].toArray();
    QList<QPointF> points;
    for(auto value:values) {
        const auto p=value.toArray();
        if(p.size()!=2)return;
        const auto point=worldToWidget({p[0].toDouble(),p[1].toDouble()});
        if(!std::isfinite(point.x())||!std::isfinite(point.y()))return;
        points.append(point);
    }
    if(points.isEmpty())return;
    const auto color=PaperChrome::selection;
    painter.save();
    painter.setPen(QPen(color,2.,Qt::DashLine,Qt::RoundCap,Qt::RoundJoin));
    painter.setBrush(Qt::NoBrush);
    if(kind=="point"||kind=="label") {
        painter.setBrush(PaperChrome::paper);
        painter.drawEllipse(points[0],5.,5.);
        if(kind=="label"&&!drawing.ghost["text"].isNull())
            painter.drawText(points[0]+QPointF(10,-10),drawing.ghost["text"].toString());
    } else if(kind=="line"&&points.size()==2) {
        const auto v=points[1]-points[0];const auto r=std::hypot(v.x(),v.y());
        if(r>0.) {
            const auto d=v/r;const auto half=QLineF(points[0],rect().center()).length()+std::hypot(width(),height());
            painter.drawLine(points[0]-d*half,points[0]+d*half);
        }
    }else if(kind=="circle") {
        const double radius=drawing.ghost["radius"].toDouble()*sheet().width()/900.*scale;
        if(std::isfinite(radius)&&radius>0.)painter.drawEllipse(points[0],radius,radius);
    }else if(kind=="triangle"&&points.size()==3) {
        painter.drawPolygon(QPolygonF(points));
    }else if((kind=="segment"||kind=="ticks")&&points.size()==2) {
        painter.drawLine(points[0],points[1]);
        if(kind=="ticks"){
            const auto d=points[1]-points[0];const auto length=std::hypot(d.x(),d.y());
            if(length>0.){
                const auto u=d/length;const auto normal=QPointF(-u.y(),u.x());
                const int count=std::clamp(drawing.ghost["count"].toInt(1),1,3);
                for(int i=0;i<count;++i){
                    const auto mid=(points[0]+points[1])/2.+u*(i-(count-1)/2.)*5.;
                    if(drawing.ghost["parallel"].toBool()){
                        painter.drawLine(mid-u*4.+normal*4.,mid+u*2.);
                        painter.drawLine(mid-u*4.-normal*4.,mid+u*2.);
                    }else painter.drawLine(mid-normal*5.,mid+normal*5.);
                }
            }
        }
    }else if(kind=="angle"&&points.size()==3) {
        const auto a=points[0]-points[1], b=points[2]-points[1];
        const double h=std::hypot(a.x(),a.y()),k=std::hypot(b.x(),b.y());
        if(h>0.&&k>0.){
            const auto u=a/h,v=b/k;
            const auto r=std::min({25.,h/2.,k/2.});
            if(drawing.ghost["right"].toBool()) {
                QPolygonF p{points[1]+u*r,points[1]+(u+v)*r,points[1]+v*r};
                painter.drawPolyline(p);
            }else{
                const double from=-std::atan2(u.y(),u.x())*180./std::numbers::pi;
                double span=-std::atan2(v.y(),v.x())*180./std::numbers::pi-from;
                span=std::remainder(span,360.);
                painter.drawArc(QRectF(points[1]-QPointF(r,r),QSizeF(2*r,2*r)),qRound(from*16),qRound(span*16));
            }
        }
    }
    painter.restore();
}

bool Canvas::seedReference(qint64 id){
    if(!geometricTool(tool)||!drawing.nodes.isEmpty())return false;
    for(const auto *part:paintOrder){
        if(part->id!=id||!part->ink||part->ink->vertices.isEmpty()||part->layer==3)continue;
        const auto role=drawingRole(*part);
        if(!drawingRoleAllowed(role))continue;
        const auto p=part->ink->vertices.front();
        pickDrawingNode({id,-1,widgetToWorld(toWidget(p)),part->name,role});
        return true;
    }
    return false;
}
