#pragma once

#include <QIcon>

namespace Icons {
enum Shape {
    Select, Point, Segment, Midpoint, Circle, Arrow, Formula, Undo, Redo, Language, Panel, Export,
    Fit, Rename, Code, Objects, CustomColor
};

QIcon get(Shape shape);
QIcon object(const QString &kind, const QColor &color);
QIcon swatch(const QColor &color, bool current);
}
