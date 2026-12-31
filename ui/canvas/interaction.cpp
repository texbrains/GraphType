#include "canvas.h"

#include <QApplication>
#include <QContextMenuEvent>
#include <QKeyEvent>
#include <QLineF>
#include <QMouseEvent>
#include <QWheelEvent>

#include <algorithm>
#include <cmath>
#include <limits>

namespace {
enum class Target { Done, Any, Point, Edge, Line, Circle, Curve, Anchor };

struct Construction {
    QStringView function;
    QStringView prefix;
    Target inputs[3];
};

Construction construction(Canvas::Tool tool) {
    using enum Canvas::Tool;
    using T = Target;
    switch (tool) {
    case Select:        return {{}, {}, {T::Any}};
    case Point:         return {{}, {}, {T::Done}};
    case Formula:
    case Text:          return {{}, {}, {T::Anchor}};
    case Segment:       return {u"segment", u"s", {T::Point, T::Point}};
    case Arrow:         return {u"arrow", u"v", {T::Point, T::Point}};
    case Midpoint:      return {u"midpoint", u"M", {T::Point, T::Point}};
    case Circle:        return {u"circle", u"c", {T::Point, T::Point}};
    case Line:          return {u"line", u"l", {T::Point, T::Point}};
    case Intersect:     return {u"intersect", u"I", {T::Curve, T::Curve}};
    case Foot:          return {u"foot", u"H", {T::Point, T::Line}};
    case Parallel:      return {u"parallel", u"p", {T::Point, T::Line}};
    case Perpendicular: return {u"perpendicular", u"n", {T::Point, T::Line}};
    case Bisector:      return {u"bisector", u"b", {T::Point, T::Point, T::Point}};
    case Tangent:       return {u"tangent", u"t", {T::Point, T::Circle}};
    case Angle:         return {u"angle", u"a", {T::Point, T::Point, T::Point}};
    case RightAngle:    return {u"rightangle", u"r", {T::Point, T::Point, T::Point}};
    case Ticks:         return {u"ticks", u"k", {T::Edge}};
    case ParallelMark:  return {u"parallelmark", u"m", {T::Edge}};
    }
    Q_UNREACHABLE();
}
}

double Canvas::Ink::outlineDistance(QPointF p) const {
    if (vertices.size() == 1)
        return std::abs(QLineF(p, vertices.front()).length() - radius);
    auto edge = [p](QPointF a, QPointF b) {
        const auto ab = b - a;
        const double squared = QPointF::dotProduct(ab, ab);
        const double t = squared == 0 ? 0 : std::clamp(QPointF::dotProduct(p - a, ab) / squared, 0., 1.);
        return QLineF(p, a + ab * t).length();
    };
    if (!strokes.isEmpty()) {
        double nearest = std::numeric_limits<double>::infinity();
        for (const auto &stroke : strokes) {
            for (qsizetype i = 1; i < stroke.size(); ++i)
                nearest = std::min(nearest, edge(stroke[i - 1], stroke[i]));
        }
        return nearest;
    }
    const double first = edge(vertices[0], vertices[1]);
    if (vertices.size() == 2)
        return first;
    if (vertices.size() == 4) {
        auto head = [&](const QPolygonF &triangle) {
            if (triangle.containsPoint(p, Qt::WindingFill))
                return 0.;
            return std::min({edge(triangle[0], triangle[1]), edge(triangle[1], triangle[2]),
                             edge(triangle[2], triangle[0])});
        };
        const double nearest = std::min(first, head(QPolygonF(vertices.sliced(1))));
        return tail.isEmpty() ? nearest : std::min(nearest, head(tail));
    }
    return std::min({first, edge(vertices[1], vertices[2]), edge(vertices[2], vertices[0])});
}

void Canvas::resetView() {
    setHover(0);
    viewZoom = 1;
    viewShift = {};
    update();
    emit zoomChanged(viewZoom);
}

void Canvas::zoomBy(double factor) {
    zoomAt(QRectF(rect()).center(), factor);
}

void Canvas::zoomAt(QPointF position, double factor) {
    if (!dragName.isEmpty() || panButton != Qt::NoButton || !std::isfinite(factor) || factor <= 0)
        return;
    const double next = std::clamp(viewZoom * factor, 0.25, 8.);
    if (next == viewZoom)
        return;
    setHover(0);
    const auto newCenter = position + (sheet().center() - position) * (next / viewZoom);
    viewShift = newCenter - QRectF(rect()).center();
    viewZoom = next;
    update();
    emit zoomChanged(viewZoom);
}

void Canvas::wheelEvent(QWheelEvent *event) {
    const double steps = event->pixelDelta().isNull() ? event->angleDelta().y() / 120.
                                                     : event->pixelDelta().y() / 100.;
    zoomAt(event->position(), std::pow(1.2, steps));
    event->accept();
}

bool Canvas::hasPicked(qint64 id) const {
    return std::ranges::find(picks, id, &Pick::id) != picks.end();
}

bool Canvas::accepts(const Fragment &part, Tool mode) const {
    if (mode == Tool::Select)
        return true;
    const auto target = construction(mode).inputs[picks.size()];
    if (part.layer == 2)
        return target == Target::Point || target == Target::Anchor;
    if (target == Target::Point)
        return false;
    const auto &kind = part.kind;
    if (kind == "segment" || kind == "arrow")
        return target == Target::Edge || target == Target::Anchor || target == Target::Line
            || target == Target::Curve;
    if (kind == "circle" || kind == "incircle" || kind == "circumcircle")
        return target == Target::Circle || target == Target::Curve;
    return (target == Target::Line || target == Target::Curve)
        && (kind == "line" || kind == "parallel" || kind == "perpendicular"
            || kind == "bisector" || kind == "tangent");
}

const Canvas::Fragment *Canvas::hit(QPointF position, Tool mode) const {
    const auto paper = sheet();
    if (mode == Tool::Point || !paper.contains(position))
        return nullptr;
    const auto controls = handles();
    for (auto it = controls.crbegin(); it != controls.crend(); ++it) {
        if ((mode == Tool::Select || !hasPicked((*it)->id))
            && handleRect(**it).adjusted(-2, -2, 2, 2).contains(position))
            return *it;
    }
    const double zoom = paper.width() / 900;
    const auto p = (position - paper.topLeft()) / zoom;
    const Fragment *point = nullptr;
    const Fragment *label = nullptr;
    const Fragment *outline = nullptr;
    const Fragment *inside = nullptr;
    double pointDistance = std::max(12 / zoom, 9.);
    double outlineDistance = std::max(6 / zoom, 2.);
    for (const auto *part : paintOrder) {
        const auto &ink = *part->ink;
        if (part->layer == 3) {
            if (mode != Tool::Select)
                break;
            if (part->bounds.contains(p))
                label = part;
        } else if (!accepts(*part, mode) || (mode != Tool::Select && hasPicked(part->id))) {
            continue;
        } else if (part->layer == 2) {
            const double distance = QLineF(p, ink.vertices.front()).length();
            if (distance <= pointDistance) {
                pointDistance = distance;
                point = part;
            }
        } else {
            if (!part->bounds.adjusted(-outlineDistance, -outlineDistance, outlineDistance,
                                       outlineDistance).contains(p))
                continue;
            if (ink.fill.style() != Qt::NoBrush && part->opacity > 0
                && (ink.vertices.size() == 1 ? QLineF(p, ink.vertices.front()).length() <= ink.radius
                                             : ink.vertices.containsPoint(p, Qt::WindingFill)))
                inside = part;
            const double distance = std::max(0., ink.outlineDistance(p) - ink.pen.widthF() / 2);
            if (distance <= outlineDistance) {
                outlineDistance = distance;
                outline = part;
            }
        }
    }
    // At low zoom the point's hit halo can cover its entire label.
    if (label && (!point || pointDistance > point->ink->radius))
        return label;
    return point ? point : outline ? outline : inside;
}

void Canvas::setTool(Tool next) {
    setHover(0);
    const auto old = picks.isEmpty() ? handleBounds() : selectionBounds();
    picks.clear();
    tool = next;
    update(old | handleBounds());
    unsetCursor();
    emit toolChanged();
}

QString Canvas::instruction() const {
    const bool start = picks.isEmpty();
    switch (tool) {
    case Tool::Select: return tr("Select an object. Drag a free point or a label to move it.");
    case Tool::Point: return tr("Click to place a point. Press Esc to return to Select.");
    case Tool::Segment:
    case Tool::Line:
    case Tool::Midpoint:
        return start ? tr("Select the first point.") : tr("Select the second point. Press Esc to cancel.");
    case Tool::Circle:
        return start ? tr("Select the center.") : tr("Select a point on the circle. Press Esc to cancel.");
    case Tool::Arrow:
        return start ? tr("Select the tail of the arrow.") : tr("Select the tip of the arrow. Press Esc to cancel.");
    case Tool::Intersect:
        return start ? tr("Select a line, segment, arrow or circle.")
                     : tr("Select another line, segment, arrow or circle. Shift-click for the second intersection.");
    case Tool::Foot:
    case Tool::Parallel:
    case Tool::Perpendicular:
        return start ? tr("Select a point.") : tr("Select a line, segment or arrow. Press Esc to cancel.");
    case Tool::Tangent:
        return start ? tr("Select a point on or outside a circle.")
                     : tr("Select the circle. Shift-click for the second tangent.");
    case Tool::Bisector:
    case Tool::Angle:
    case Tool::RightAngle:
        if (start)
            return tr("Select a point on the first arm of the angle.");
        return picks.size() == 1 ? tr("Select the vertex of the angle.")
                                 : tr("Select a point on the other arm. Press Esc to cancel.");
    case Tool::Ticks:
    case Tool::ParallelMark:
        return tr("Select a segment or arrow. Shift-click for two marks, %1-click for three.")
            .arg(QKeySequence(Qt::CTRL | Qt::Key_3).toString(QKeySequence::NativeText).chopped(1)
                .remove('+'));
    case Tool::Formula:
        return tr("Select a point, segment or arrow to attach a formula.");
    case Tool::Text:
        return tr("Select a point, segment or arrow to attach text.");
    }
    Q_UNREACHABLE();
}

void Canvas::construct(const Fragment &part, Qt::KeyboardModifiers modifiers) {
    // Keep a selected object's hidden inputs available until the last pick.
    const auto old = handleBounds();
    if (old.isEmpty())
        emit selected(part.id);
    if (tool == Tool::Formula || tool == Tool::Text) {
        emit annotationRequested(part.id, tool == Tool::Formula);
        return;
    }
    const auto spec = construction(tool);
    const auto next = picks.size() + 1;
    if (next < std::ssize(spec.inputs) && spec.inputs[next] != Target::Done) {
        picks.append({part.id, part.name});
        update(old | handleBounds() | inkRect(sheet(), part.bounds, true));
        emit toolChanged();
        return;
    }
    QStringList args;
    for (const auto &pick : std::as_const(picks))
        args << pick.name;
    args << part.name;
    const bool mark = tool == Tool::Ticks || tool == Tool::ParallelMark;
    if (mark && modifiers.testFlag(Qt::ControlModifier))
        args << "3";
    else if ((mark || tool == Tool::Intersect || tool == Tool::Tangent)
             && modifiers.testFlag(Qt::ShiftModifier))
        args << "2";
    setTool(tool);
    emit add(spec.prefix.toString(), spec.function.toString() + "(" + args.join(", ") + ")");
}

void Canvas::keyPressEvent(QKeyEvent *event) {
    if (event->key() != Qt::Key_Space || event->modifiers() != Qt::NoModifier) {
        QWidget::keyPressEvent(event);
        return;
    }
    if (!event->isAutoRepeat() && dragName.isEmpty()) {
        setHover(0);
        spaceHeld = true;
        if (panButton == Qt::NoButton)
            setCursor(Qt::OpenHandCursor);
    }
}

void Canvas::keyReleaseEvent(QKeyEvent *event) {
    if (event->key() != Qt::Key_Space) {
        QWidget::keyReleaseEvent(event);
        return;
    }
    if (spaceHeld && !event->isAutoRepeat()) {
        spaceHeld = false;
        if (panButton == Qt::NoButton)
            unsetCursor();
    }
}

void Canvas::mousePressEvent(QMouseEvent *event) {
    if (panButton != Qt::NoButton || !dragName.isEmpty())
        return;
    setHover(0);
    if (event->button() == Qt::MiddleButton || (event->button() == Qt::LeftButton && spaceHeld)) {
        panButton = event->button();
        panStart = sheet().center() - QRectF(rect()).center() - event->position();
        setCursor(Qt::ClosedHandCursor);
        return;
    }
    if (event->button() != Qt::LeftButton)
        return;
    origin = event->position();
    const auto paper = sheet();
    if (!paper.contains(origin)) {
        if (tool == Tool::Select)
            emit selected(0);
        return;
    }
    if (tool == Tool::Point) {
        const auto offset = (origin - paper.center()) * (900.0 / paper.width() / scale);
        emit add({}, QString("(%1, %2)").arg(center.x() + offset.x(), 0, 'g', 12)
                                        .arg(center.y() - offset.y(), 0, 'g', 12));
        return;
    }
    const auto *part = hit(origin, tool);
    if (tool != Tool::Select) {
        if (part)
            construct(*part, event->modifiers());
        return;
    }
    if (part && part->draggable()) {
        dragLabel = part->layer == 3;
        pixelsPerUnit = paper.width() / 900;
        if (dragLabel) {
            // Start at the *displayed* label position, including automatic
            // avoidance and the exact grab point within the label.
            dragName = part->labelName;
            dragStart = part->bounds.center() - part->labelAnchor;
        } else {
            dragName = part->point["name"].toString();
            dragStart = {part->point["x"].toDouble(), part->point["y"].toDouble()};
            pixelsPerUnit *= scale;
        }
        setCursor(Qt::ClosedHandCursor);
    }
    if (!part || !hiddenPoints.contains(part->id))
        emit selected(part ? part->id : 0);
}

void Canvas::sendMove(QPointF position, bool preview) {
    const QPointF delta = (position - origin) / pixelsPerUnit;
    if (dragLabel)
        emit labelMoved(dragName, dragStart.x() + delta.x(), dragStart.y() + delta.y(), preview);
    else
        emit moved(dragName, dragStart.x() + delta.x(), dragStart.y() - delta.y(), preview);
}

void Canvas::mouseMoveEvent(QMouseEvent *event) {
    if (panButton != Qt::NoButton) {
        viewShift = panStart + event->position();
        update();
        return;
    }
    if (spaceHeld) {
        setCursor(Qt::OpenHandCursor);
        return;
    }
    if (dragName.isEmpty()) {
        const auto *part = hit(event->position(), tool);
        setHover(part ? part->id : 0);
        if (tool == Tool::Select) {
            setCursor(!part ? Qt::ArrowCursor : part->draggable() ? Qt::OpenHandCursor
                                                                  : Qt::PointingHandCursor);
        } else
            setCursor(part ? Qt::PointingHandCursor : Qt::CrossCursor);
        return;
    }
    if (!dragging && (event->position() - origin).manhattanLength() < QApplication::startDragDistance())
        return;
    dragging = true;
    sendMove(event->position(), true);
}

void Canvas::mouseReleaseEvent(QMouseEvent *event) {
    if (panButton != Qt::NoButton) {
        if (event->button() == panButton) {
            viewShift = panStart + event->position();
            panButton = Qt::NoButton;
            if (spaceHeld)
                setCursor(Qt::OpenHandCursor);
            else
                unsetCursor();
            update();
        }
        return;
    }
    if (event->button() != Qt::LeftButton)
        return;
    if (dragging) {
        update(handleBounds());
        sendMove(event->position(), false);
    }
    dragging = false;
    dragName.clear();
    unsetCursor();
}

void Canvas::leaveEvent(QEvent *event) {
    setHover(0);
    if (dragName.isEmpty() && panButton == Qt::NoButton)
        unsetCursor();
    QWidget::leaveEvent(event);
}

bool Canvas::event(QEvent *event) {
    const auto type = event->type();
    if (type == QEvent::WindowDeactivate || type == QEvent::FocusOut || type == QEvent::UngrabMouse
        || (type == QEvent::EnabledChange && !isEnabled())) {
        spaceHeld = false;
        panButton = Qt::NoButton;
        setHover(0);
        unsetCursor();
    }
    return QWidget::event(event);
}

void Canvas::contextMenuEvent(QContextMenuEvent *event) {
    if (!isEnabled() || !dragName.isEmpty() || panButton != Qt::NoButton)
        return;
    setHover(0);
    if (event->reason() == QContextMenuEvent::Keyboard) {
        auto target = rect().center();
        for (const auto *part : paintOrder) {
            if (part->id == selectedId) {
                const auto visible = inkRect(sheet(), part->bounds, false).intersected(rect());
                if (!visible.isEmpty())
                    target = visible.center();
                break;
            }
        }
        emit contextRequested(selectedId, mapToGlobal(target));
    } else {
        const auto *part = hit(event->pos(), Tool::Select);
        emit contextRequested(part ? part->id : 0, event->globalPos());
    }
}
