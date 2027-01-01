#include "snapping.h"

#include <QLineF>

#include <algorithm>
#include <cmath>
#include <limits>
#include <vector>

namespace {
constexpr double eps = 1e-8;
double distance(QPointF a, QPointF b) { return std::hypot(a.x()-b.x(), a.y()-b.y()); }
double cross(QPointF a,QPointF b) { return a.x()*b.y()-a.y()*b.x(); }
bool finite(QPointF p) { return std::isfinite(p.x()) && std::isfinite(p.y()); }

struct Line {
    QPointF a, u;
    double length;
    bool infinite;
    bool accepts(double t) const { return infinite || (t >= -eps && t <= length+eps); }
};

std::optional<Line> line(const Snap::Curve &c) {
    const QPointF d=c.b-c.a;
    const double length=std::hypot(d.x(),d.y());
    if (!std::isfinite(length) || length <= eps) return {};
    return Line{c.a,d/length,length,c.type==Snap::Curve::Line};
}

std::optional<QPointF> nearest(QPointF p, const Snap::Curve &c) {
    if(c.type==Snap::Curve::Circle) {
        const double d=distance(p,c.a);
        if(!std::isfinite(d) || d<=eps || c.radius<=eps || !std::isfinite(c.radius)) return {};
        return c.a+(p-c.a)/d*c.radius;
    }
    const auto l=line(c);
    if(!l)return {};
    double t=QPointF::dotProduct(p-l->a,l->u);
    if(!l->infinite)t=std::clamp(t,0.,l->length);
    return l->a+l->u*t;
}

QList<QPointF> intersect(const Snap::Curve &first,const Snap::Curve &second) {
    const bool firstCircle=first.type==Snap::Curve::Circle, secondCircle=second.type==Snap::Curve::Circle;
    if(!firstCircle && !secondCircle) {
        const auto a=line(first),b=line(second);
        if(!a || !b)return {};
        const double den=cross(a->u,b->u);
        if(std::abs(den)<=eps)return {};
        const auto d=b->a-a->a;
        const double t=cross(d,b->u)/den, v=cross(d,a->u)/den;
        if(a->accepts(t) && b->accepts(v))return {a->a+a->u*t};
        return {};
    }
    if(firstCircle && secondCircle) {
        const double d=distance(first.a,second.a), r=first.radius,s=second.radius;
        if(!std::isfinite(d)||d<=eps||r<=eps||s<=eps||d>r+s+eps||d<std::abs(r-s)-eps)return {};
        const auto u=(second.a-first.a)/d;
        // Scaled computation avoids unnecessary squaring of distant circles.
        const double a=(d+(r-s)*((r+s)/d))/2.;
        if(!std::isfinite(a) || std::abs(a)>r+eps)return {};
        const double h=r*std::sqrt(std::max(0.,1.-(a/r)*(a/r)));
        const auto at=first.a+u*a;
        const QPointF v(-u.y()*h,u.x()*h);
        return h<=eps ? QList<QPointF>{at}:QList<QPointF>{at+v,at-v};
    }
    const auto &circle=firstCircle?first:second;
    const auto l=line(firstCircle?second:first);
    if(!l || circle.radius<=eps)return {};
    const auto d=circle.a-l->a;
    const double along=QPointF::dotProduct(d,l->u);
    const double normal=std::abs(cross(d,l->u));
    if(!std::isfinite(normal)||normal>circle.radius+eps)return {};
    const double ratio=normal/circle.radius;
    const double h=circle.radius*std::sqrt(std::max(0.,1.-ratio*ratio));
    QList<QPointF> result;
    for(double t:{along-h,along+h}) {
        if(l->accepts(t)) {
            const auto x=l->a+l->u*t;
            if(result.isEmpty() || distance(result.front(),x)>eps) result.append(x);
        }
    }
    return result;
}

bool discrete(Snap::Kind k) {
    using enum Snap::Kind;
    return k==Point || k==Midpoint || k==Center || k==Intersection || k==Grid;
}
}

Snap::Result Snap::resolve(QPointF raw, const Targets &targets, const Options &opt,
                           const std::optional<Result> &previous) {
    Result best{raw,Kind::None,{},{}};
    if(!finite(raw)||!opt.viewport.isValid())return best;
    const auto usable=opt.viewport.adjusted(-opt.tolerance,-opt.tolerance,opt.tolerance,opt.tolerance);
    if(!usable.contains(raw))return best;
    // Release hysteresis keeps a discrete point steady as the mouse trembles,
    // but projections and guides follow continuously along their locus.
    if(previous && discrete(previous->kind) && finite(previous->position)
       && ((previous->kind==Kind::Grid && opt.grid) || (previous->kind!=Kind::Grid && opt.geometry))
       && previous->kind!=Kind::Grid && opt.viewport.contains(previous->position) && distance(raw,previous->position)<=opt.tolerance*1.35)
        return *previous;
    double limit=opt.tolerance;
    auto consider=[&](QPointF p,Kind kind) {
        if(!finite(p)||!opt.viewport.contains(p))return;
        const double d=distance(p,raw);
        if(d<=limit && (best.kind==Kind::None || d<limit-eps)) {
            best={p,kind,{},{}};
            limit=d;
        }
    };
    if(opt.geometry) {
        for(const auto &anchor:targets.anchors)consider(anchor.position,anchor.kind);
        if(best.kind!=Kind::None)return best;
        struct Near { const Curve *curve; QPointF point; double distance; };
        std::vector<Near> nearby;
        nearby.reserve(targets.curves.size());
        for(const auto &curve:targets.curves) {
            const auto p=nearest(raw,curve);
            if(!p || !finite(*p))continue;
            const double d=distance(*p,raw);
            if(d<=opt.tolerance+eps)nearby.push_back({&curve,*p,d});
        }
        // Every intersection in the tolerance disk lies on two nearby curves.
        // Limit pathological dense coincidence work to the 24 nearest curves.
        std::stable_sort(nearby.begin(),nearby.end(),[](const Near &a,const Near &b){return a.distance<b.distance;});
        constexpr size_t maxCurves=24;
        const size_t count=std::min(maxCurves,nearby.size());
        for(size_t i=0;i<count;++i)
            for(size_t j=i+1;j<count;++j)
                for(const auto &p:intersect(*nearby[i].curve,*nearby[j].curve))
                    consider(p,Kind::Intersection);
        if(best.kind!=Kind::None)return best;
        for(const auto &item:nearby)consider(item.point,Kind::Projection);
        if(best.kind!=Kind::None)return best;
    }
    if(opt.guides) {
        double dx=opt.tolerance,dy=opt.tolerance;
        for(const auto &anchor:targets.anchors) {
            if(!finite(anchor.position)||!usable.contains(anchor.position))continue;
            const auto px=std::abs(raw.x()-anchor.position.x()),py=std::abs(raw.y()-anchor.position.y());
            if(px<dx){dx=px;best.guideX=anchor.position.x();}
            if(py<dy){dy=py;best.guideY=anchor.position.y();}
        }
        if(best.guideX||best.guideY){
            best.kind=Kind::Guide;
            if(best.guideX)best.position.setX(*best.guideX);
            if(best.guideY)best.position.setY(*best.guideY);
            return best;
        }
    }
    if(opt.grid && previous && previous->kind==Kind::Grid && opt.viewport.contains(previous->position)
       && distance(raw,previous->position)<=opt.tolerance*1.35) return *previous;
    if(opt.grid && std::isfinite(opt.gridSpacing) && opt.gridSpacing>eps) {
        const auto d=(raw-opt.gridOrigin)/opt.gridSpacing;
        if(std::abs(d.x())<9e15&&std::abs(d.y())<9e15)
            consider(opt.gridOrigin+QPointF(std::round(d.x()),std::round(d.y()))*opt.gridSpacing,Kind::Grid);
    }
    return best;
}
