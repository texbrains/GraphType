#pragma once

#include <QCoreApplication>
#include <QList>
#include <QString>

namespace PlaneCurveFields {
inline QString tr(const char *text) { return QCoreApplication::translate("PlaneCurveFields", text); }
struct Field { QString label; QString initial; };
inline QList<Field> fields(const QString &kind) {
    if (kind == "conic")
        return {{tr("A (x^2)"),"1"},{tr("B (xy)"),"0"},{tr("C (y^2)"),"1"},
                {tr("D (x)"),"0"},{tr("E (y)"),"0"},{tr("F (constant)"),"-4"}};
    if (kind == "ellipse" || kind == "hyperbola")
        return {{tr("Center x"),"0"},{tr("Center y"),"0"},
                {tr("Semi-axis a"),"2"},{tr("Semi-axis b"),"1"},{tr("Rotation (rad)"),"0"}};
    if (kind == "parabola")
        return {{tr("Vertex x"),"0"},{tr("Vertex y"),"0"},{tr("Focal parameter p"),"0.5"},{tr("Rotation (rad)"),"0"}};
    if (kind == "implicit")
        return {{tr("F(x, y) = 0"),"x^2+y^2-4"}};
    return {};
}
inline bool isPlane(const QString &kind) { return !fields(kind).isEmpty(); }
inline QString classification(const QString &kind) {
    if (kind == "ellipse") return tr("Ellipse");
    if (kind == "hyperbola") return tr("Hyperbola");
    if (kind == "parabola") return tr("Parabola");
    if (kind == "intersecting_lines") return tr("Intersecting lines");
    if (kind == "parallel_lines") return tr("Parallel lines");
    if (kind == "double_line") return tr("Double line");
    if (kind == "line") return tr("Line");
    if (kind == "point") return tr("Single point");
    if (kind == "empty") return tr("Empty locus");
    if (kind == "whole_plane") return tr("Entire plane");
    if (kind == "uncertain") return tr("Uncertain classification");
    return tr("Undefined");
}
inline QString hint() { return tr("The coordinate-system bounds define the finite plotting window. Parameters may reference named values and sliders."); }
}
