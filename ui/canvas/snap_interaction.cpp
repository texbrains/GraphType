#include "canvas.h"
#include "paper_chrome.h"

#include <QPainter>
#include <algorithm>
#include <cmath>

void Canvas::setMotionResolver(std::function<QSet<qint64>(const QList<qint64>&)> resolver) {
    motionResolver=std::move(resolver);
}

void Canvas::setSnapSettings(SnapSettings settings) {
    if(!std::isfinite(settings.spacing)||settings.spacing<0.)settings.spacing=0.;
    snapConfig=settings;
    clearSnap();
    if(!dragName.isEmpty() && snapConfig.enabled)
        dragSnapTargets=snapTargets(snapExcluded);
    update();
}

QPointF Canvas::worldToWidget(QPointF world) const {
    const auto p=world-center;
    return sheet().center()+QPointF(p.x(),-p.y())*(sheet().width()/900.*scale);
}

QPointF Canvas::widgetToWorld(QPointF widget) const {
    const auto d=widget-sheet().center();
    return center+worldDelta(d);
}

double Canvas::gridWorldSpacing() const {
    if(snapConfig.spacing>0.)return snapConfig.spacing;
    const double pixels=sheet().width()/900.*scale;
    if(!std::isfinite(pixels)||pixels<=0.)return 1.;
    const double desired=56./pixels;
    if(!std::isfinite(desired)||desired<=0.)return 1.;
    const double decade=std::pow(10.,std::floor(std::log10(desired)));
    if(!std::isfinite(decade)||decade<=0.)return desired;
    double step=decade;
    for(double mult:{1.,2.,5.,10.}) {
        const double candidate=decade*mult;
        if(std::abs(std::log(candidate/desired))<std::abs(std::log(step/desired)))step=candidate;
    }
    return step;
}

Snap::Targets Canvas::snapTargets(const QSet<qint64> &exclude) const {
    Snap::Targets targets;
    const auto viewport=QRectF(rect()).adjusted(-15,-15,15,15);
    const auto paper=sheet();
    const double zoom=paper.width()/900.;
    auto screenAt=[&](QPointF p){return paper.topLeft()+p*zoom;};
    auto addAnchor=[&](QPointF p,Snap::Kind kind) {
        const auto screen=screenAt(p);
        if(viewport.contains(screen))
            targets.anchors.append({screen,kind});
    };
    auto addSegment=[&](QPointF a,QPointF b,bool infinite=false) {
        const auto x=screenAt(a),y=screenAt(b);
        targets.curves.append({infinite?Snap::Curve::Line:Snap::Curve::Segment,x,y,0.});
        if(!infinite){
            addAnchor(a,Snap::Kind::Point);
            addAnchor(b,Snap::Kind::Point);
            addAnchor((a+b)/2.,Snap::Kind::Midpoint);
        }
    };
    for(const auto *part:paintOrder) {
        if(exclude.contains(part->id)||!part->visibleInk()||part->layer==3)continue;
        const auto &v=part->ink->vertices;
        if(part->layer==2 && !v.isEmpty()) {
            addAnchor(v.front(),Snap::Kind::Point);
        } else if(part->infinite && v.size()==2) {
            addSegment(v[0],v[1],true);
        } else if(part->layer==0&&v.size()==1) {
            targets.curves.append({Snap::Curve::Circle,screenAt(v.front()),{},part->ink->radius*zoom});
            addAnchor(v.front(),Snap::Kind::Center);
        } else if((part->kind=="segment"||part->kind=="arrow")&&v.size()>=2) {
            addSegment(v[0],v[1]);
        } else if(part->kind=="triangle"&&v.size()==3) {
            for(int i=0;i<3;++i)addSegment(v[i],v[(i+1)%3]);
        }
    }
    return targets;
}

void Canvas::startSnapDrag(const QList<qint64> &ids,QPointF anchor) {
    dragSnapAnchor=anchor;
    snapExcluded=motionResolver?motionResolver(ids):QSet<qint64>(ids.begin(),ids.end());
    if(snapConfig.enabled)dragSnapTargets=snapTargets(snapExcluded);
}

QRegion Canvas::snapOverlayBounds() const {
    if(!activeSnap||activeSnap->kind==Snap::Kind::None)return {};
    const auto &s=*activeSnap;
    QRegion region(QRectF(s.position-QPointF(10,30),QSizeF(182,55)).toAlignedRect());
    if(s.guideX)region+=QRect(qRound(*s.guideX)-3,0,7,height());
    if(s.guideY)region+=QRect(0,qRound(*s.guideY)-3,width(),7);
    return region.intersected(rect());
}

void Canvas::clearSnap() {
    if(!activeSnap)return;
    const auto old=snapOverlayBounds();
    activeSnap.reset();
    if(!old.isEmpty())update(old);
}

QPointF Canvas::snapPosition(QPointF raw,Qt::KeyboardModifiers modifiers,bool duringDrag) {
    Profile::Span elapsed("qt_snap");
    if(!snapConfig.enabled||scale<=0.||modifiers.testFlag(Qt::AltModifier)) {
        clearSnap();
        return raw;
    }
    const Snap::Options options{snapConfig.toGeometry,snapConfig.guides,snapConfig.toGrid,
                                worldToWidget({0,0}),gridWorldSpacing()*sheet().width()/900.*scale,
                                paperPreview?sheet().intersected(QRectF(rect())):QRectF(rect()),10.};
    const auto result=Snap::resolve(raw,duringDrag?dragSnapTargets:snapTargets({}),options,activeSnap);
    if(!activeSnap||*activeSnap!=result){
        const auto old=snapOverlayBounds();
        activeSnap=result;
        const auto dirty=old|snapOverlayBounds();
        if(!dirty.isEmpty())update(dirty);
    }
    return result.position;
}

void Canvas::paintGrid(QPainter &painter) const {
    if(!snapConfig.gridVisible||scale<=0.)return;
    const auto view=paperPreview?sheet().intersected(QRectF(rect())):QRectF(rect());
    if(!view.isValid())return;
    const auto zero=worldToWidget({0,0});
    double step=gridWorldSpacing()*sheet().width()/900.*scale;
    if(!std::isfinite(step)||step<=0.||!std::isfinite(zero.x())||!std::isfinite(zero.y()))return;
    // In a very distant view, show every 10th (or 100th...) manual line.
    // The underlying snap spacing remains exactly the configured world value.
    if(step<10.)step*=std::pow(10.,std::ceil(std::log10(10./step)));
    if(!std::isfinite(step)||step<8.)return;
    painter.save();
    painter.setClipRect(view,Qt::IntersectClip);
    painter.setRenderHint(QPainter::Antialiasing,false);
    auto lines=[&](double origin,double min,double max,bool vertical) {
        const double index=std::ceil((min-origin)/step);
        if(!std::isfinite(index)||std::abs(index)>9e15)return;
        double pos=std::fma(index,step,origin);
        for(int i=0;pos<=max+1. && i<3000;++i,pos+=step){
            if(pos<min-1.)continue;
            const double tick=index+i;
            painter.setPen(QPen(std::abs(tick)<.5?PaperChrome::gridOrigin:
                      std::abs(std::fmod(tick,5.))<.5?PaperChrome::gridMajor:PaperChrome::gridMinor,1.));
            const auto x=qRound(pos)+.5;
            if(vertical)painter.drawLine(QPointF(x,view.top()),QPointF(x,view.bottom()));
            else painter.drawLine(QPointF(view.left(),x),QPointF(view.right(),x));
        }
    };
    lines(zero.x(),view.left(),view.right(),true);
    lines(zero.y(),view.top(),view.bottom(),false);
    painter.restore();
}

void Canvas::paintSnapOverlay(QPainter &painter) const {
    if(!activeSnap||activeSnap->kind==Snap::Kind::None)return;
    const auto &s=*activeSnap;
    const auto view=paperPreview?sheet().intersected(QRectF(rect())):QRectF(rect());
    painter.save();
    painter.setClipRect(view,Qt::IntersectClip);
    painter.setRenderHint(QPainter::Antialiasing);
    const auto color=s.kind==Snap::Kind::Guide?PaperChrome::guide:PaperChrome::selection;
    painter.setPen(QPen(color,1.,Qt::DashLine));
    if(s.guideX)painter.drawLine(QPointF(*s.guideX,view.top()),QPointF(*s.guideX,view.bottom()));
    if(s.guideY)painter.drawLine(QPointF(view.left(),*s.guideY),QPointF(view.right(),*s.guideY));
    painter.setPen(QPen(color,1.5));
    painter.setBrush(PaperChrome::withAlpha(PaperChrome::paper,215));
    painter.drawEllipse(s.position,4.,4.);
    QString tag;
    switch(s.kind) {
        case Snap::Kind::Point:tag=tr("Point snap");break;
        case Snap::Kind::Midpoint:tag=tr("Midpoint snap");break;
        case Snap::Kind::Center:tag=tr("Center snap");break;
        case Snap::Kind::Intersection:tag=tr("Intersection snap");break;
        case Snap::Kind::Projection:tag=tr("Curve snap");break;
        case Snap::Kind::Guide:tag=tr("Alignment guide");break;
        case Snap::Kind::Grid:tag=tr("Grid snap");break;
        default:break;
    }
    const auto font=painter.fontMetrics();
    const QRectF badge(s.position+QPointF(10,-26),QSizeF(font.horizontalAdvance(tag)+12,font.height()+6));
    painter.setPen(Qt::NoPen);
    painter.setBrush(PaperChrome::withAlpha(PaperChrome::paper,240));
    painter.drawRoundedRect(badge,4,4);
    painter.setPen(color);
    painter.drawText(badge,Qt::AlignCenter,tag);
    painter.restore();
}
