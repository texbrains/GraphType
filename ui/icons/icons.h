#pragma once

#include <QIcon>

namespace Icons {
enum Shape {
    Select, Point, Segment, Midpoint, Circle, Arrow, Formula, Text,
    Line, Intersect, Foot, Parallel, Perpendicular, Bisector, Tangent, Angle, RightAngle, Ticks, ParallelMark,
    Axis, Legend, Measure, Undo, Redo, Language, Panel, Export,
    Fit, Rename, Code, Objects, CustomColor, Visible, Hidden, Lock, Unlock
};

QIcon get(Shape shape);
QIcon object(const QString &kind, const QColor &color);
QIcon swatch(const QColor &color, bool current);
}
