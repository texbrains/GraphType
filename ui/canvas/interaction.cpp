#include "canvas.h"

#include <QApplication>
#include <QHash>
#include <QContextMenuEvent>
#include <QKeyEvent>
#include <QLineF>
#include <QMouseEvent>
#include <QPainterPathStroker>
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
    case Polyline: case Polygon: case QuadraticBezier: case CubicBezier: return {{}, {}, {T::Point}};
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
    case LineBisector:  return {u"linebisector", u"b", {T::Line, T::Line}};
    case Tangent:       return {u"tangent", u"t", {T::Point, T::Circle}};
    case Angle:         return {u"angle", u"a", {T::Point, T::Point, T::Point}};
    case RightAngle:    return {u"rightangle", u"r", {T::Point, T::Point, T::Point}};
    case Ticks:         return {u"ticks", u"k", {T::Edge}};
    case ParallelMark:  return {u"parallelmark", u"m", {T::Edge}};
    }
    Q_UNREACHABLE();
}
}

double Canvas::Ink::outlineDistance(QPointF p, bool infinite) const {
    if (infinite) {
        const auto a = vertices[0];
        const auto d = vertices[1] - a;
        const double length = std::hypot(d.x(), d.y());
        return std::abs((p.x() - a.x()) * (d.y() / length)
                        - (p.y() - a.y()) * (d.x() / length));
    }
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
    clearSnap();
    setHover(0);
    viewZoom = 1;
    viewShift = {};
    update();
    emit zoomChanged(viewZoom);
}

void Canvas::resetDocumentView() {
    freeViewZoom = 1;
    freeViewShift = {};
    resetView();
}

void Canvas::fitView() {
    if (!dragName.isEmpty() || panButton != Qt::NoButton)
        return;
    clearSnap();
    setHover(0);
    const auto target = paperPreview ? QRectF(0, 0, 900, 640) : contentRegion;
    const double base = sheet().width() / (900 * viewZoom);
    viewZoom = std::clamp(std::min((width() - 40) / target.width(),
                                  (height() - 40) / target.height()) / base, 0.001, 64.);
    viewShift = (QPointF(450, 320) - target.center()) * (base * viewZoom);
    update();
    emit zoomChanged(viewZoom);
}

void Canvas::setPaperPreview(bool enabled) {
    if (paperPreview == enabled || !dragName.isEmpty() || panButton != Qt::NoButton)
        return;
    clearSnap();
    paperPreview = enabled;
    if (enabled) {
        freeViewZoom = viewZoom;
        freeViewShift = viewShift;
        resetView();
    } else {
        viewZoom = freeViewZoom;
        viewShift = freeViewShift;
        update();
        emit zoomChanged(viewZoom);
    }
}

QRectF Canvas::visibleBounds() const {
    const auto paper = sheet();
    const double zoom = paper.width() / 900.;
    const QRectF visible((QRectF(rect()).topLeft() - paper.topLeft()) / zoom,
                         QRectF(rect()).size() / zoom);
    return paperPreview ? visible.intersected(QRectF(0, 0, 900, 640)) : visible;
}

QRectF Canvas::drawingClip() const {
    return visibleBounds();
}

void Canvas::zoomBy(double factor) {
    zoomAt(QRectF(rect()).center(), factor);
}

void Canvas::zoomAt(QPointF position, double factor) {
    if (!dragName.isEmpty() || marquee || panButton != Qt::NoButton || !std::isfinite(factor) || factor <= 0)
        return;
    const double next = std::clamp(viewZoom * factor, 0.001, 64.);
    if (next == viewZoom)
        return;
    setHover(0);
    clearSnap();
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
    if (pathTool(mode)) return part.layer == 2;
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
            || kind == "bisector" || kind == "linebisector" || kind == "tangent" || kind=="tangentat" || kind=="leveltangent");
}

const Canvas::Fragment *Canvas::hit(QPointF position, Tool mode) const {
    const auto paper = sheet();
    if (mode == Tool::Point || (paperPreview && !paper.contains(position)))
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
    double pointDistance = std::numeric_limits<double>::infinity();
    double outlineDistance = std::max(6 / zoom, 2.);
    for (const auto *part : paintOrder) {
        const auto &ink = *part->ink;
        if (!part->visibleInk()) continue;
        if (part->layer == 3) {
            if (mode != Tool::Select)
                break;
            if (part->bounds.contains(p))
                label = part;
        } else if (!accepts(*part, mode) || (mode != Tool::Select && hasPicked(part->id))) {
            continue;
        } else if (part->layer == 2) {
            const double distance = QLineF(p, ink.vertices.front()).length();
            if (distance <= std::max(12 / zoom, ink.radius * 1.2) && distance <= pointDistance) {
                pointDistance = distance;
                point = part;
            }
        } else {
            if (!part->infinite && !part->bounds.adjusted(-outlineDistance, -outlineDistance, outlineDistance,
                                       outlineDistance).contains(p))
                continue;
            if (ink.fill.style() != Qt::NoBrush && part->opacity * part->fillOpacity > 0
                && (!ink.geometryPath.isEmpty() ? ink.geometryPath.contains(p) :
                    ink.vertices.size() == 1 ? QLineF(p, ink.vertices.front()).length() <= ink.radius
                                             : ink.vertices.containsPoint(p, Qt::WindingFill)))
                inside = part;
            if (part->strokeOpacity <= 0.) continue;
            double distance;
            if (!ink.geometryPath.isEmpty() && !ink.region) {
                QPainterPathStroker stroker;
                stroker.setJoinStyle(Qt::RoundJoin);
                stroker.setCapStyle(Qt::RoundCap);
                auto contains = [&](double tolerance) {
                    stroker.setWidth(std::max(0.001, ink.pen.widthF() + 2*tolerance));
                    return stroker.createStroke(ink.geometryPath).contains(p);
                };
                if (!contains(outlineDistance)) continue;
                double lo=0., hi=outlineDistance;
                for (int i=0;i<5;++i) {
                    const auto mid=(lo+hi)/2;
                    if (contains(mid)) hi=mid; else lo=mid;
                }
                distance=hi;
            } else {
                distance=std::max(0., ink.outlineDistance(p, part->infinite)-ink.pen.widthF()/2);
            }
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
    if (marquee || !dragName.isEmpty()) {
        const bool active = dragging;
        cancelDrag();
        if (active) emit dragCancelled();
    }
    clearSnap();
    setHover(0);
    const auto old = picks.isEmpty() ? handleBounds() : selectionBounds();
    picks.clear();
    if (!pathPoints.isEmpty()) update();
    pathPoints = {};
    pathVerbs.clear();
    nextPathArity=1;
    pathHover.reset();
    tool = next;
    update(old | handleBounds());
    unsetCursor();
    emit toolChanged();
}

QString Canvas::instruction() const {
    const bool start = picks.isEmpty();
    auto cancelHint = [this](const QString &prompt) { return prompt + " " + tr("Press Esc to cancel."); };
    switch (tool) {
    case Tool::Select: return selection.size() > 1 ? tr("Drag the selection to move its construction inputs.") : tr("Select an object. Drag a free point or a label to move it.");
    case Tool::Point: return tr("Click to place a point. Press Esc to return to Select.");
    case Tool::Polyline: case Tool::Polygon:
        return tr("1 Line, 2 Quadratic, 3 Cubic. Next: %1. Enter completes; Backspace removes node; Esc cancels.")
            .arg(pathPoints.isEmpty()?tr("start point"):
                nextPathArity-pathPending()==1?tr("endpoint"):tr("control point"));
    case Tool::QuadraticBezier:
        return pathPoints.isEmpty()?cancelHint(tr("Choose the start of the quadratic Bezier.")):pathPoints.size()==1?cancelHint(tr("Choose the quadratic control point.")):cancelHint(tr("Choose the endpoint."));
    case Tool::CubicBezier:
        return pathPoints.isEmpty()?cancelHint(tr("Choose the start of the cubic Bezier.")):pathPoints.size()==1?cancelHint(tr("Choose the first control point.")):pathPoints.size()==2?cancelHint(tr("Choose the second control point.")):cancelHint(tr("Choose the endpoint."));
    case Tool::Segment:
    case Tool::Line:
    case Tool::Midpoint:
        return start ? cancelHint(tr("Select the first point.")) : tr("Select the second point. Press Esc to cancel.");
    case Tool::Circle:
        return start ? cancelHint(tr("Select the center.")) : tr("Select a point on the circle. Press Esc to cancel.");
    case Tool::Arrow:
        return start ? cancelHint(tr("Select the tail of the arrow.")) : tr("Select the tip of the arrow. Press Esc to cancel.");
    case Tool::Intersect:
        return start ? cancelHint(tr("Select a line, segment, arrow or circle."))
                     : cancelHint(tr("Select another line, segment, arrow or circle. Shift-click for the second intersection."));
    case Tool::Foot:
    case Tool::Parallel:
    case Tool::Perpendicular:
        return start ? cancelHint(tr("Select a point.")) : tr("Select a line, segment or arrow. Press Esc to cancel.");
    case Tool::Tangent:
        return start ? cancelHint(tr("Select a point on or outside a circle."))
                     : cancelHint(tr("Select the circle. Shift-click for the second tangent."));
    case Tool::LineBisector:
        return start ? cancelHint(tr("Select a line, segment or arrow."))
                     : cancelHint(tr("Select another line, segment or arrow. Shift-click for the other bisector."));
    case Tool::Bisector:
    case Tool::Angle:
    case Tool::RightAngle:
        if (start)
            return cancelHint(tr("Select a point on the first arm of the angle."));
        return picks.size() == 1 ? cancelHint(tr("Select the vertex of the angle."))
                                 : tr("Select a point on the other arm. Press Esc to cancel.");
    case Tool::Ticks:
    case Tool::ParallelMark:
        return cancelHint(tr("Select a segment or arrow. Shift-click for two marks, %1-click for three.")
            .arg(QKeySequence(Qt::CTRL | Qt::Key_3).toString(QKeySequence::NativeText).chopped(1)
                .remove('+')));
    case Tool::Formula:
        return cancelHint(tr("Select a point, segment or arrow to attach a formula."));
    case Tool::Text:
        return cancelHint(tr("Select a point, segment or arrow to attach text."));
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
        update(old | handleBounds() | inkRect(sheet(), part, true));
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
    else if ((mark || tool == Tool::Intersect || tool == Tool::Tangent || tool == Tool::LineBisector)
             && modifiers.testFlag(Qt::ShiftModifier))
        args << "2";
    setTool(tool);
    emit add(spec.prefix.toString(), spec.function.toString() + "(" + args.join(", ") + ")");
}

bool Canvas::pathTool(Tool mode) {
    return mode==Tool::Polyline || mode==Tool::Polygon || mode==Tool::QuadraticBezier || mode==Tool::CubicBezier;
}

int Canvas::pathPending() const {
    int count=pathPoints.isEmpty()?0:static_cast<int>(pathPoints.size()-1);
    for (int arity:pathVerbs) count-=arity;
    return count;
}
void Canvas::pickPathPoint(QPointF position, Qt::KeyboardModifiers modifiers) {
    if (pathPoints.size()>=769) return;
    QJsonObject node;
    if (const auto *p=hit(position,tool); p && p->layer==2) {
        node={{"name",p->name},{"x",p->point["x"]},{"y",p->point["y"]}};
    } else {
        const auto world=widgetToWorld(snapPosition(position,modifiers,false));
        node={{"x",world.x()},{"y",world.y()}};
    }
    pathPoints.append(node);
    if ((tool==Tool::Polyline || tool==Tool::Polygon) && pathPending()==nextPathArity)
        pathVerbs.append(nextPathArity);
    pathHover.reset();
    clearSnap();
    update();
    emit toolChanged();
    if ((tool==Tool::QuadraticBezier && pathPoints.size()==3) ||
        (tool==Tool::CubicBezier && pathPoints.size()==4) || pathVerbs.size()==256) finishPath();
}

void Canvas::finishPath() {
    const int required=tool==Tool::Polygon||tool==Tool::QuadraticBezier?3:tool==Tool::CubicBezier?4:2;
    if (pathPoints.size()<required) return;
    const bool multi=tool==Tool::Polyline || tool==Tool::Polygon;
    if (multi && (pathVerbs.isEmpty() || pathPending()!=0)) return;
    const bool mixed=multi && std::ranges::any_of(pathVerbs,[](int arity){return arity!=1;});
    const QString mode=mixed?(tool==Tool::Polygon?"closedpath":"path"):
        tool==Tool::Polygon?"polygon":tool==Tool::Polyline?"polyline":"bezier";
    auto nodes=pathPoints;
    if (mixed) {
        qsizetype index=0;
        for(int arity:pathVerbs) {
            index+=arity;
            auto end=nodes[index].toObject();
            end["arity"]=arity;
            nodes.replace(index,end);
        }
    }
    setTool(tool);
    emit pathCreated(mode,nodes);
}

void Canvas::keyPressEvent(QKeyEvent *event) {
    if ((tool==Tool::Polyline || tool==Tool::Polygon) && event->modifiers()==Qt::NoModifier &&
        event->key()>=Qt::Key_1 && event->key()<=Qt::Key_3) {
        if(pathPending()==0) nextPathArity=event->key()-Qt::Key_0;
        emit toolChanged();update();event->accept();return;
    }
    if (pathTool(tool) && !pathPoints.isEmpty()) {
        if (event->key()==Qt::Key_Backspace) {
            if ((tool==Tool::Polyline || tool==Tool::Polygon) && pathPending()==0 && !pathVerbs.isEmpty())
                nextPathArity=pathVerbs.takeLast();
            pathPoints.removeLast(); pathHover.reset(); update(); emit toolChanged(); event->accept(); return;
        }
        if (event->key()==Qt::Key_Return || event->key()==Qt::Key_Enter) {
            finishPath(); event->accept(); return;
        }
    }
    if (event->key() == Qt::Key_Escape && (marquee || !dragName.isEmpty())) {
        const bool active = dragging;
        cancelDrag();
        if (active) emit dragCancelled();
        event->accept();
        return;
    }
    if (event->key() != Qt::Key_Space || event->modifiers() != Qt::NoModifier) {
        QWidget::keyPressEvent(event);
        return;
    }
    if (!event->isAutoRepeat() && dragName.isEmpty() && !marquee) {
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
    if (panButton != Qt::NoButton || !dragName.isEmpty() || marquee)
        return;
    setHover(0);
    if (event->button() == Qt::MiddleButton || (event->button() == Qt::LeftButton && spaceHeld)) {
        clearSnap();
        panButton = event->button();
        panStart = sheet().center() - QRectF(rect()).center() - event->position();
        setCursor(Qt::ClosedHandCursor);
        return;
    }
    if (event->button() != Qt::LeftButton)
        return;
    origin = event->position();
    const auto paper = sheet();
    if (paperPreview && !paper.contains(origin)) {
        clearSnap();
        if (tool == Tool::Select)
            emit selected(0);
        return;
    }
    if (pathTool(tool)) { pickPathPoint(origin,event->modifiers()); return; }
    if (tool == Tool::Point) {
        const auto world = widgetToWorld(snapPosition(origin,event->modifiers(),false));
        clearSnap();
        emit add({}, QString("(%1, %2)").arg(world.x(), 0, 'g', 12)
                                        .arg(world.y(), 0, 'g', 12));
        return;
    }
    clearSnap();
    const auto *part = hit(origin, tool);
    if (tool != Tool::Select) {
        if (part)
            construct(*part, event->modifiers());
        return;
    }
    const auto mods = event->modifiers();
    if (!part) {
        marquee = true;
        marqueeEnd = origin;
        marqueeModifiers = mods;
        marqueeBase = mods.testFlag(Qt::ControlModifier) || mods.testFlag(Qt::ShiftModifier)
            ? selection : QList<qint64>{};
        if (marqueeBase.isEmpty() && !(mods & (Qt::ControlModifier | Qt::ShiftModifier)))
            emit selected(0);
        return;
    }
    if (mods & (Qt::ControlModifier | Qt::ShiftModifier)) {
        auto ids = selection;
        if (mods.testFlag(Qt::ControlModifier) && ids.contains(part->id))
            ids.removeAll(part->id);
        else if (!ids.contains(part->id))
            ids.append(part->id);
        emit selectionSetRequested(ids, ids.contains(part->id) ? part->id : ids.value(0));
        return;
    }
    const bool pathBody=part->kind=="path" || part->kind=="closedpath" || part->kind=="region";
    if ((selection.size() > 1 && selectionIds.contains(part->id)) || pathBody) {
        if (pathBody && !selectionIds.contains(part->id)) emit selected(part->id);
        if (part->locked) return;
        dragGroup = pathBody && !selectionIds.contains(part->id)?QList<qint64>{part->id}:selection;
        dragLabel = false;
        pixelsPerUnit = paper.width() / 900;
        bool pureLabels = true;
        QSet<qint64> collected;
        for (const auto *node : paintOrder) {
            if (!selectionIds.contains(node->id)) continue;
            if (node->layer != 3 || node->locked || node->kind == "axis" || node->kind == "coords") {
                pureLabels = false;
                break;
            }
            if (!collected.contains(node->id)) {
                dragLabels.append({node->labelName, node->bounds.center() - node->labelAnchor});
                collected.insert(node->id);
            }
        }
        if (!pureLabels || collected.size() != selection.size()) {
            dragLabels.clear();
            if (translationValidator && !translationValidator(dragGroup)) {
                dragGroup.clear();
                return;
            }
            pixelsPerUnit *= scale;
            // Prefer the grabbed free control as the snap anchor. Otherwise
            // use the finite selected construction's bounds, never a line's
            // fake extent or a dependent label's unrelated rectangle.
            QPointF anchor=origin;
            if(part->layer==2)
                anchor=toWidget(part->bounds.center());
            else {
                QRectF finite;
                for(const auto *node:paintOrder)
                    if(selectionIds.contains(node->id) && node->layer!=3 && !node->infinite && node->visibleInk())
                        finite=finite.isNull()?node->bounds:finite.united(node->bounds);
                if(finite.isValid())anchor=toWidget(finite.center());
            }
            startSnapDrag(dragGroup,anchor);
        }
        dragName = QStringLiteral("<selection>");
        setCursor(Qt::ClosedHandCursor);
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
            startSnapDrag({part->id},worldToWidget(dragStart));
        }
        setCursor(Qt::ClosedHandCursor);
    }
    if (!part || !hiddenPoints.contains(part->id))
        emit selected(part ? part->id : 0);
}

void Canvas::sendMove(QPointF position, bool preview, Qt::KeyboardModifiers modifiers) {
    const Profile::Scope input(Profile::inputKey());
    Profile::Span elapsed("qt_input_send_move");
    QPointF pixels=position-origin;
    if(!dragLabel && dragLabels.isEmpty()) {
        const auto desired=dragSnapAnchor+pixels;
        pixels+=snapPosition(desired,modifiers,true)-desired;
    }
    const QPointF delta = pixels / pixelsPerUnit;
    if (!dragGroup.isEmpty()) {
        if (dragLabels.isEmpty())
            emit groupMoved(dragGroup, delta.x(), -delta.y(), preview);
        else {
            QJsonArray edits;
            for (const auto &label : dragLabels)
                edits.append(QJsonObject{{"op", "label"}, {"name", label.name},
                    {"offset", QJsonArray{label.offset.x() + delta.x(), label.offset.y() + delta.y()}}});
            emit batchLabelsMoved(edits, preview);
        }
        return;
    }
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
    if (marquee) {
        const auto old = marqueeRect().toAlignedRect().adjusted(-3,-3,3,3);
        marqueeEnd = event->position();
        update(old.united(marqueeRect().toAlignedRect().adjusted(-3,-3,3,3)));
        return;
    }
    if (dragName.isEmpty()) {
        if (pathTool(tool)) {
            const auto *part=hit(event->position(),tool);
            setHover(part?part->id:0);
            pathHover=part?QPointF(part->point["x"].toDouble(),part->point["y"].toDouble()):
                widgetToWorld(snapPosition(event->position(),event->modifiers(),false));
            setCursor(Qt::CrossCursor); update(); return;
        }
        if(tool==Tool::Point && snapConfig.enabled) {
            (void)snapPosition(event->position(),event->modifiers(),false);
            setCursor(Qt::CrossCursor);
            return;
        }
        clearSnap();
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
    sendMove(event->position(), true, event->modifiers());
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
    if (marquee) {
        marqueeEnd = event->position();
        finishMarquee();
        return;
    }
    if (dragging) {
        update(handleBounds());
        sendMove(event->position(), false, event->modifiers());
    }
    cancelDrag();
}

void Canvas::cancelDrag() {
    dragging = false;
    dragName.clear();
    dragGroup.clear();
    dragLabels.clear();
    dragSnapTargets={};
    snapExcluded.clear();
    clearSnap();
    if (marquee) {
        marquee = false;
        marqueeBase.clear();
        update();
    }
    unsetCursor();
}

void Canvas::leaveEvent(QEvent *event) {
    if(pathHover) {pathHover.reset(); update();}
    setHover(0);
    if(dragName.isEmpty())clearSnap();
    if (dragName.isEmpty() && panButton == Qt::NoButton)
        unsetCursor();
    QWidget::leaveEvent(event);
}

bool Canvas::event(QEvent *event) {
    const auto type = event->type();
    if ((type == QEvent::UngrabMouse || type == QEvent::WindowDeactivate) && (!dragName.isEmpty() || marquee)) {
        cancelDrag();
        emit dragCancelled();
    }
    if (type == QEvent::WindowDeactivate || type == QEvent::FocusOut || type == QEvent::UngrabMouse
        || (type == QEvent::EnabledChange && !isEnabled())) {
        spaceHeld = false;
        panButton = Qt::NoButton;
        clearSnap();
        setHover(0);
        unsetCursor();
    }
    return QWidget::event(event);
}

void Canvas::contextMenuEvent(QContextMenuEvent *event) {
    if (!isEnabled() || !dragName.isEmpty() || marquee || panButton != Qt::NoButton)
        return;
    setHover(0);
    if (event->reason() == QContextMenuEvent::Keyboard) {
        auto target = rect().center();
        for (const auto *part : paintOrder) {
            if (part->id == selectedId) {
                const auto visible = inkRect(sheet(), *part, false).intersected(rect());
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


QRectF Canvas::marqueeRect() const {
    return QRectF(origin, marqueeEnd).normalized();
}

bool Canvas::inMarquee(const Fragment &part, const QRectF &box, bool crossing) const {
    if (!part.visibleInk())
        return false;
    const auto &ink = *part.ink;
    if (part.infinite)
        return crossing && part.strokeOpacity > 0.
               && !ink.lineIn(box.adjusted(-ink.pen.widthF()/2, -ink.pen.widthF()/2,
                                           ink.pen.widthF()/2, ink.pen.widthF()/2)).isNull();
    if (!crossing)
        return box.contains(part.bounds);
    if (!box.intersects(part.bounds))
        return false;
    if (part.layer == 3)
        return true;
    QPainterPath outline;
    if (!ink.geometryPath.isEmpty()) { outline=ink.geometryPath; }
    else if (!ink.strokes.isEmpty()) {
        for (const auto &stroke : ink.strokes) {
            if (stroke.isEmpty()) continue;
            outline.moveTo(stroke.front());
            for (qsizetype i=1; i<stroke.size(); ++i) outline.lineTo(stroke[i]);
        }
    } else if (ink.vertices.size() == 1) {
        const auto circleCenter = ink.vertices.front();
        outline.addEllipse(circleCenter, ink.radius, ink.radius);
    } else if (ink.vertices.size() == 3) {
        outline.addPolygon(ink.vertices);
        outline.closeSubpath();
    } else if (ink.vertices.size() >= 2) {
        outline.moveTo(ink.vertices[0]);
        outline.lineTo(ink.vertices[1]);
        if (ink.vertices.size() == 4) {
            outline.moveTo(ink.vertices[2]);
            outline.lineTo(ink.vertices[1]);
            outline.lineTo(ink.vertices[3]);
            if (!ink.openHead) outline.closeSubpath();
            if (!ink.tail.isEmpty()) { outline.addPolygon(ink.tail); outline.closeSubpath(); }
        }
    }
    if (ink.fill.style() != Qt::NoBrush && part.fillOpacity > 0. && outline.intersects(box))
        return true;
    if (part.strokeOpacity <= 0.)
        return false;
    QPainterPathStroker stroker;
    stroker.setWidth(std::max(ink.pen.widthF(), 0.1));
    if (stroker.createStroke(outline).intersects(box))
        return true;
    // Closed arrowhead ink follows stroke opacity, independent of brush.
    return ink.vertices.size() == 4 && !ink.openHead && outline.intersects(box);
}

void Canvas::finishMarquee() {
    const auto screenBox = marqueeRect();
    auto ids = marqueeBase;
    const auto paper = sheet();
    const double zoom = paper.width() / 900.;
    const QRectF box = QRectF((screenBox.topLeft() - paper.topLeft()) / zoom,
                              screenBox.size() / zoom).intersected(drawingClip());
    const bool crossing = marqueeEnd.x() < origin.x();
    // Labels belonging to visible geometry do not determine containment. A
    // left-to-right box must contain ALL visible principal parts of an object;
    // right-to-left crossing needs only one real intersection.
    QSet<qint64> geometry;
    for (const auto *part : paintOrder)
        if (part->layer != 3 && part->visibleInk()) geometry.insert(part->id);
    if (box.isValid() && screenBox.width() >= 3 && screenBox.height() >= 3) {
        QHash<qint64,bool> included;
        QList<qint64> order;
        for (const auto *part : paintOrder) {
            if (!part->visibleInk() || (part->layer == 3 && geometry.contains(part->id)))
                continue;
            const bool inside = inMarquee(*part, box, crossing);
            auto prior = included.find(part->id);
            if (prior == included.end()) {
                included.insert(part->id, inside);
                order.append(part->id);
            } else {
                prior.value() = crossing ? prior.value() || inside : prior.value() && inside;
            }
        }
        for (auto id : order) {
            if (!included.value(id)) continue;
            if (marqueeModifiers.testFlag(Qt::ControlModifier) && ids.contains(id))
                ids.removeAll(id);
            else if (!ids.contains(id))
                ids.append(id);
        }
    }
    marquee = false;
    marqueeBase.clear();
    update();
    emit selectionSetRequested(ids, ids.value(0));
}
