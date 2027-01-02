#pragma once

#include <QIcon>
#include <functional>

namespace Icons {
enum Shape {
    Select, Point, Segment, Midpoint, Circle, Arrow, Formula, Text,
    Line, Intersect, Foot, Parallel, Perpendicular, Bisector, Tangent, Angle, RightAngle, Ticks, ParallelMark,
    Polyline, Polygon, Bezier, Axis, Legend, Measure, Undo, Redo, Language, Panel, Export,
    Fit, Rename, Code, Objects, CustomColor, Visible, Hidden, Lock, Unlock, Appearance, Grid, Paper
};

QIcon get(Shape shape);
QIcon themed(const QString &id, std::function<QPixmap(QIcon::Mode, QIcon::State)> render);
QIcon object(const QString &kind, const QColor &color);
QIcon swatch(const QColor &color, bool current);
}
