#include "canvas.h"
#include "paper_chrome.h"

#include <QApplication>
#include <QMouseEvent>
#include <QPainter>
#include <QPolygonF>
#include <algorithm>
#include <cmath>

bool Canvas::pathTool(Tool mode) {
    return mode==Tool::Polyline || mode==Tool::Polygon || mode==Tool::QuadraticBezier || mode==Tool::CubicBezier;
}
bool Canvas::twoPointTool(Tool mode) {
    return mode==Tool::Segment || mode==Tool::Line || mode==Tool::Arrow || mode==Tool::Circle;
}
bool Canvas::directTool(Tool mode) {
    return mode==Tool::Point || twoPointTool(mode) || pathTool(mode);
}

int Canvas::pathPending() const {
    int pending=drawing.nodes.isEmpty()?0:static_cast<int>(drawing.nodes.size()-1);
    for(int arity:drawing.arities) pending-=arity;
    return pending;
}

const Canvas::DrawingNode *Canvas::drawingHover() const {
    return drawing.candidate>=0 && drawing.candidate<drawing.candidates.size()
        ? &drawing.candidates[drawing.candidate] : nullptr;
}

QRegion Canvas::drawingBounds() const {
    if (!directTool(tool) || (drawing.nodes.isEmpty() && !drawingHover() && !drawing.press)) return {};
    if (tool==Tool::Line && (!drawing.nodes.isEmpty() || drawing.press)) return QRegion(rect());
    QList<QPointF> points;
    for(const auto &n:drawing.nodes) points.append(worldToWidget(n.world));
    if(drawing.press) points.append(worldToWidget(drawing.press->node.world));
    if(const auto *n=drawingHover()) points.append(worldToWidget(n->world));
    if(points.isEmpty())return {};
    QRectF area(points.front(),points.front());
    for(const auto &p:points) {
        area.setLeft(std::min(area.left(),p.x()));area.setRight(std::max(area.right(),p.x()));
        area.setTop(std::min(area.top(),p.y()));area.setBottom(std::max(area.bottom(),p.y()));
    }
    if(tool==Tool::Circle && points.size()>=2) {
        const auto circleCenter=points.front();
        const auto r=QLineF(circleCenter,points.back()).length();
        area=area.united(QRectF(circleCenter-QPointF(r,r),QSizeF(r*2,r*2)));
    }
    // Includes candidate badge, handles, arrow head and temporary measurement.
    return QRegion(area.adjusted(-310,-80,310,80).intersected(QRectF(rect())).toAlignedRect());
}

void Canvas::clearDrawingHover() {
    const auto old=drawingBounds();
    drawing.candidates.clear();
    drawing.candidate=0;
    drawing.pinned=false;
    clearSnap();
    if(!old.isEmpty())update(old);
}
void Canvas::clearDrawing() {
    const auto old=drawingBounds();
    drawing={};
    clearSnap();
    if(!old.isEmpty())update(old);
}

void Canvas::updateDrawingCandidate(QPointF position,Qt::KeyboardModifiers mods) {
    if(drawing.awaiting || !directTool(tool) || scale<=0.)return;
    const auto old=drawingBounds();
    if(paperPreview && !sheet().contains(position)) {
        clearDrawingHover();return;
    }
    if(drawing.press && (position-drawing.press->pixel).manhattanLength()>=QApplication::startDragDistance())
        drawing.press->dragged=true;
    const std::optional<DrawingNode> prior=drawingHover()?std::optional<DrawingNode>(*drawingHover()):std::nullopt;
    struct Hit {DrawingNode node;double distance;bool handle;};
    QList<Hit> hits;
    auto add=[&](const Fragment &part,bool handle) {
        if(part.layer!=2)return;
        const auto world=QPointF(part.point["x"].toDouble(),part.point["y"].toDouble());
        const auto distance=QLineF(position,worldToWidget(world)).length();
        const auto tolerance=handle?10.:std::max(12.,part.ink->radius*sheet().width()/900.*1.2);
        if(distance<=tolerance)
            hits.append({{part.id,-1,world,part.name},distance,handle});
    };
    for(const auto *h:handles())add(*h,true);
    for(const auto *part:paintOrder) {
        if(part->layer==2 && part->visibleInk())add(*part,false);
    }
    std::sort(hits.begin(),hits.end(),[](const Hit &a,const Hit &b){
        if(a.handle!=b.handle)return a.handle;
        if(a.distance!=b.distance)return a.distance<b.distance;
        return a.node.id<b.node.id;
    });
    drawing.candidates.clear();
    // Closing on the first draft node uses the SAME eventual point, never
    // an extra coincident hidden point. A Bezier closure retains its controls.
    if(tool==Tool::Polygon && drawing.nodes.size()>=3 &&
        QLineF(position,worldToWidget(drawing.nodes.first().world)).length()<=12. &&
        (pathPending()==0 || pathPending()==drawing.nextArity-1)) {
        auto first=drawing.nodes.first();
        first.draftIndex=0;first.id=0;
        drawing.candidates.append(first);
    }
    for(const auto &h:hits) {
        if(drawing.candidates.size()>=8)break;
        if(std::none_of(drawing.candidates.cbegin(),drawing.candidates.cend(),[&](const auto &x){return x.sameIdentity(h.node);}))
            drawing.candidates.append(h.node);
    }
    // The final alternative is explicitly a NEW free point even at the
    // position of another point. Snapping it never creates a dependency.
    drawing.candidates.append({0,-1,widgetToWorld(position),{}});
    drawing.candidate=0;
    if(drawing.pinned && prior && QLineF(position,drawing.pinnedAt).length()<=14. && drawing.candidates.size()>1) {
        const auto found=std::find_if(drawing.candidates.cbegin(),drawing.candidates.cend(),
            [&](const auto &n){return n.sameIdentity(*prior);});
        if(found!=drawing.candidates.cend())
            drawing.candidate=static_cast<int>(found-drawing.candidates.cbegin());
        else drawing.pinned=false;
    } else drawing.pinned=false;
    drawing.raw=position;drawing.mods=mods;
    auto &active=drawing.candidates[drawing.candidate];
    if(active.id==0 && active.draftIndex<0)
        active.world=widgetToWorld(snapPosition(position,mods,false));
    else clearSnap();
    setHover(active.id);
    update(old|drawingBounds());
}

void Canvas::cycleDrawingCandidate(bool backward) {
    if(drawing.awaiting || drawing.candidates.size()<2)return;
    const auto old=drawingBounds();
    const int count=static_cast<int>(drawing.candidates.size());
    drawing.candidate=(drawing.candidate+(backward?count-1:1))%count;
    drawing.pinned=true;
    drawing.pinnedAt=drawing.raw;
    auto &active=drawing.candidates[drawing.candidate];
    if(active.id==0 && active.draftIndex<0)
        active.world=widgetToWorld(snapPosition(drawing.raw,drawing.mods,false));
    else clearSnap();
    setHover(active.id);
    update(old|drawingBounds());
}

void Canvas::beginDrawing(QPointF position,Qt::KeyboardModifiers mods) {
    if(drawing.awaiting || drawing.press)return;
    updateDrawingCandidate(position,mods);
    if(const auto *node=drawingHover()) {
        drawing.press=DrawingPress{*node,position,false};
        drawing.error.clear();
    }
}

void Canvas::releaseDrawing(QPointF position,Qt::KeyboardModifiers mods) {
    if(drawing.skipRelease) {drawing.skipRelease=false;return;}
    if(!drawing.press || drawing.awaiting)return;
    updateDrawingCandidate(position,mods);
    const auto press=*drawing.press;
    drawing.press.reset();
    if(!drawingHover()) {update();return;}
    const auto endpoint=press.dragged?*drawingHover():press.node;
    if(tool==Tool::Point) {
        if(press.dragged)return;
        if(endpoint.id) {
            emit selected(endpoint.id);return;
        }
        pickDrawingNode(endpoint);return;
    }
    const auto empty=drawing.nodes.isEmpty();
    if(press.dragged && empty && (twoPointTool(tool)||tool==Tool::Polyline||tool==Tool::Polygon)) {
        pickDrawingNode(press.node);
        if(!drawing.awaiting)pickDrawingNode(endpoint);
    }else pickDrawingNode(endpoint);
}

void Canvas::mouseDoubleClickEvent(QMouseEvent *event) {
    if(event->button()==Qt::LeftButton && (tool==Tool::Polyline||tool==Tool::Polygon)) {
        // Qt sends a normal first press/release before the double-click.
        // Consume at most one endpoint, including synthetic double-clicks.
        if(!drawing.nodes.isEmpty()&&!drawing.awaiting) {
            if(QLineF(event->position(),worldToWidget(drawing.nodes.last().world)).length()>QApplication::startDragDistance()) {
                updateDrawingCandidate(event->position(),event->modifiers());
                if(const auto *n=drawingHover())pickDrawingNode(*n);
            }
            if(!drawing.awaiting)finishDrawing();
        }
        drawing.skipRelease=true;
        event->accept();return;
    }
    QWidget::mouseDoubleClickEvent(event);
}

void Canvas::pickDrawingNode(DrawingNode node) {
    if(drawing.awaiting||drawing.nodes.size()>=769)return;
    const auto old=drawingBounds();
    drawing.error.clear();
    const bool multi=tool==Tool::Polyline||tool==Tool::Polygon;
    if(tool==Tool::Polygon && node.draftIndex==0 && pathPending()==0) {
        finishDrawing();return;
    }
    if(!drawing.nodes.isEmpty() && (twoPointTool(tool)||(multi&&drawing.nextArity==1))
        && node.world==drawing.nodes.last().world) {
        drawing.error=tr("Choose a different position.");
        emit toolChanged();update(old|drawingBounds());return;
    }
    drawing.nodes.append(node);
    if(multi && pathPending()==drawing.nextArity)
        drawing.arities.append(drawing.nextArity);
    clearSnap();
    update(old|drawingBounds());
    emit toolChanged();
    if(tool==Tool::Point || (twoPointTool(tool)&&drawing.nodes.size()==2)
        || (tool==Tool::QuadraticBezier&&drawing.nodes.size()==3)
        || (tool==Tool::CubicBezier&&drawing.nodes.size()==4)
        || (tool==Tool::Polygon&&node.draftIndex==0&&pathPending()==0)
        || drawing.arities.size()==256)finishDrawing();
}

void Canvas::finishDrawing() {
    if(drawing.awaiting)return;
    const bool multi=tool==Tool::Polyline || tool==Tool::Polygon;
    const int required=tool==Tool::Point?1:tool==Tool::Polygon||tool==Tool::QuadraticBezier?3:tool==Tool::CubicBezier?4:2;
    if(drawing.nodes.size()<required || (multi&&(drawing.arities.isEmpty()||pathPending()!=0))) {
        drawing.error=tr("Complete the current construction first.");emit toolChanged();return;
    }
    const bool mixed=multi&&std::ranges::any_of(drawing.arities,[](int arity){return arity!=1;});
    const QString mode=tool==Tool::Point?"point":tool==Tool::Segment?"segment":tool==Tool::Line?"line":
        tool==Tool::Arrow?"arrow":tool==Tool::Circle?"circle":
        mixed?(tool==Tool::Polygon?"closedpath":"path"):
        tool==Tool::Polygon?"polygon":tool==Tool::Polyline?"polyline":"bezier";
    QJsonArray points,arities;
    for(const auto &n:drawing.nodes) {
        if(n.draftIndex>=0)points.append(QJsonObject{{"draftIndex",n.draftIndex}});
        else if(n.id)points.append(QJsonObject{{"id",n.id}});
        else points.append(QJsonObject{{"position",QJsonArray{n.world.x(),n.world.y()}}});
    }
    if(mixed)for(int arity:drawing.arities)arities.append(arity);
    drawing.awaiting=true;
    drawing.press.reset();
    clearDrawingHover();
    emit drawingCreated(mode,points,arities);
}

void Canvas::drawingResult(bool ok,const QString &reason) {
    if(!drawing.awaiting)return; // stale response or accepted frame already reset the draft
    if(ok)clearDrawing();
    else {
        drawing.awaiting=false;
        drawing.error=reason.isEmpty()?tr("The drawing operation was not completed."):reason;
        if(tool==Tool::Point)drawing.nodes.clear();
        else if(twoPointTool(tool)||tool==Tool::QuadraticBezier||tool==Tool::CubicBezier)
            if(!drawing.nodes.isEmpty())drawing.nodes.removeLast();
    }
    emit toolChanged();
    update();
}

void Canvas::drawDrawingDraft(QPainter &painter) const {
    if(!directTool(tool))return;
    QList<QPointF> nodes;
    QList<QPointF> world;
    for(const auto &n:drawing.nodes) {world.append(n.world);nodes.append(worldToWidget(n.world));}
    if(nodes.isEmpty() && drawing.press && drawing.press->dragged && tool!=Tool::Point) {
        world.append(drawing.press->node.world);nodes.append(worldToWidget(drawing.press->node.world));
    }
    const auto confirmed=nodes.size();
    const auto *hover=drawingHover();
    if(hover && !drawing.awaiting) {world.append(hover->world);nodes.append(worldToWidget(hover->world));}
    if(nodes.isEmpty())return;
    painter.save();
    if(paperPreview)painter.setClipRect(sheet());
    painter.setRenderHint(QPainter::Antialiasing);
    const auto color=PaperChrome::selection;
    painter.setBrush(Qt::NoBrush);
    painter.setPen(QPen(color,1.5,Qt::DashLine,Qt::RoundCap,Qt::RoundJoin));
    QString value;
    if(twoPointTool(tool)&&nodes.size()>=2) {
        const auto a=nodes.front(),b=nodes.back();
        const auto span=b-a;
        const auto r=QLineF(a,b).length();
        if(tool==Tool::Circle) {
            painter.drawEllipse(a,r,r);painter.drawLine(a,b);
            value=tr("Radius: %1").arg(QLineF(world.front(),world.back()).length(),0,'g',6);
        }else if(tool==Tool::Line&&r>0.) {
            const auto dir=span/r;
            const auto half=QLineF(a,rect().center()).length()+std::hypot(width(),height());
            painter.drawLine(a-dir*half,a+dir*half);
        }else {
            painter.drawLine(a,b);
            if(tool==Tool::Arrow&&r>1.) {
                const auto dir=span/r;
                const QPointF normal(-dir.y(),dir.x());
                painter.drawLine(b,b-dir*12.+normal*5.);
                painter.drawLine(b,b-dir*12.-normal*5.);
            }
            value=tr("Length: %1").arg(QLineF(world.front(),world.back()).length(),0,'g',6);
        }
    }else if(pathTool(tool)) {
        painter.drawPolyline(QPolygonF(nodes));
        QPainterPath preview;preview.moveTo(nodes.front());
        if(tool==Tool::QuadraticBezier&&nodes.size()==3)preview.quadTo(nodes[1],nodes[2]);
        else if(tool==Tool::CubicBezier&&nodes.size()==4)preview.cubicTo(nodes[1],nodes[2],nodes[3]);
        else if(tool==Tool::Polyline||tool==Tool::Polygon) {
            qsizetype i=1;
            auto add=[&](int arity) {
                if(i+arity>nodes.size())return;
                if(arity==1)preview.lineTo(nodes[i]);
                else if(arity==2)preview.quadTo(nodes[i],nodes[i+1]);
                else preview.cubicTo(nodes[i],nodes[i+1],nodes[i+2]);
                i+=arity;
            };
            for(int arity:drawing.arities)add(arity);
            if(nodes.size()-i==drawing.nextArity)add(drawing.nextArity);
            if(tool==Tool::Polygon&&nodes.size()>2&&i==nodes.size())preview.closeSubpath();
        }
        painter.setPen(QPen(color,2.,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
        painter.drawPath(preview);
    }
    painter.setPen(QPen(color,1.5));
    painter.setBrush(PaperChrome::paper);
    for(int i=0;i<confirmed;++i)painter.drawEllipse(nodes[i],3.5,3.5);
    if(hover&&!drawing.awaiting) {
        const auto pos=nodes.back();
        painter.drawEllipse(pos,4.5,4.5);
        QString label=hover->draftIndex==0?tr("Close path"):
            hover->id?tr("Reuse point %1").arg(hover->name):tr("Free point");
        if(!value.isEmpty())label+="  "+value;
        if(drawing.candidates.size()>1)label+="  "+tr("Tab: other candidate");
        const auto fm=painter.fontMetrics();
        const auto clip=paperPreview?sheet().intersected(QRectF(rect())):QRectF(rect());
        const double badgeWidth=std::min({double(fm.horizontalAdvance(label)+14),310.,std::max(14.,clip.width()-6.)});
        QRectF badge(pos+QPointF(10,12),QSizeF(badgeWidth,fm.height()+8));
        if(badge.right()>clip.right())badge.moveRight(clip.right()-3.);
        if(badge.left()<clip.left())badge.moveLeft(clip.left()+3.);
        if(badge.bottom()>clip.bottom())badge.moveBottom(pos.y()-10.);
        painter.setPen(QPen(color,1.));
        painter.setBrush(PaperChrome::withAlpha(PaperChrome::paper,240));painter.drawRoundedRect(badge,4,4);
        painter.drawText(badge,Qt::AlignCenter,fm.elidedText(label,Qt::ElideRight,qRound(badgeWidth-12.)));
    }
    painter.restore();
}
