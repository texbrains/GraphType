#pragma once

#include <QList>
#include <QPointF>
#include <QRectF>
#include <optional>

namespace Snap {
enum class Kind { None, Point, Midpoint, Center, Intersection, Projection, Guide, Grid };

struct Anchor {
    QPointF position;
    Kind kind = Kind::Point;
};

struct Curve {
    enum Type { Segment, Line, Circle } type;
    QPointF a;
    QPointF b; // second endpoint for a line or segment
    double radius = 0.; // circle center is a
};

struct Targets {
    QList<Anchor> anchors;
    QList<Curve> curves;
};

struct Options {
    bool geometry = true;
    bool guides = true;
    bool grid = true;
    QPointF gridOrigin;
    double gridSpacing = 0.;
    QRectF viewport;
    double tolerance = 10.; // logical screen pixels
};

struct Result {
    QPointF position;
    Kind kind = Kind::None;
    std::optional<double> guideX, guideY;
    bool operator==(const Result &) const = default;
};

Result resolve(QPointF raw, const Targets &targets, const Options &options,
               const std::optional<Result> &previous = {});
}
