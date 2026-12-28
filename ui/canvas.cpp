#include "canvas.h"

#include <QApplication>
#include <QContextMenuEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLineF>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QRegion>
#include <QWheelEvent>

#include <algorithm>
#include <cmath>
#include <tuple>

namespace {
constexpr int halo = 5; // Logical pixels independent of page zoom.

// Clip in page coordinates before converting large, off-page constructions to integers.
QRect inkRect(const QRectF &paper, const QRectF &bounds, bool highlighted) {
    const double zoom = paper.width() / 900;
    const double pad = highlighted ? halo / zoom : 0;
    const auto clipped = bounds.adjusted(-pad, -pad, pad, pad).intersected(QRectF(0, 0, 900, 640));
    if (clipped.isEmpty())
        return {};
    const QRectF ink(paper.topLeft() + clipped.topLeft() * zoom, clipped.size() * zoom);
    return ink.toAlignedRect().adjusted(-2, -2, 2, 2);
}

bool coordinates(const QJsonArray &values, qsizetype size) {
    return values.size() == size && std::all_of(values.begin(), values.end(),
                                               [](const QJsonValue &v) { return v.isDouble(); });
}
}

Canvas::Canvas(QWidget *parent) : QWidget(parent) {
    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);
    setMinimumSize(350, 300);
    QPixmap tile(16, 16);
    tile.fill(QColor("#f4f5f8"));
    QPainter dots(&tile);
    dots.setPen(QColor("#d6dbe5"));
    dots.drawPoint(8, 8);
    dots.end();
    desk.setTexture(tile);
}

bool Canvas::Ink::readGeometry(const QJsonObject &body, int layer) {
    const auto stroke = QColor::fromString(body["stroke"].toString());
    const auto width = body["width"].toDouble();
    if (!stroke.isValid() || width <= 0)
        return false;
    pen = QPen(stroke, width, Qt::SolidLine, Qt::FlatCap, Qt::RoundJoin);
    if (layer == 1) {
        const bool segment = body.contains("line");
        const bool arrow = body.contains("arrow");
        const auto coords = body[arrow ? "arrow" : segment ? "line" : "triangle"].toArray();
        if (!coordinates(coords, arrow ? 8 : segment ? 4 : 6))
            return false;
        for (int i = 0; i < coords.size(); i += 2)
            vertices << QPointF(coords[i].toDouble(), coords[i + 1].toDouble());
        return true;
    }
    const auto circle = body["circle"].toArray();
    if (!coordinates(circle, 3))
        return false;
    vertices << QPointF(circle[0].toDouble(), circle[1].toDouble());
    radius = circle[2].toDouble();
    const auto color = body["fill"].toString();
    if (color != "none") {
        const auto shade = QColor::fromString(color);
        if (!shade.isValid())
            return false;
        fill = QBrush(shade);
    }
    return radius >= 0;
}

void Canvas::Ink::draw(QPainter &painter) const {
    if (vertices.size() == 1)
        painter.drawEllipse(vertices.front(), radius, radius);
    else if (vertices.size() == 3)
        painter.drawPolygon(vertices);
    else {
        painter.drawLine(vertices[0], vertices[1]);
        if (vertices.size() == 4) {
            // The last three vertices form the filled arrowhead, starting at the tip.
            painter.setBrush(painter.pen().color());
            painter.setPen(Qt::NoPen);
            painter.drawPolygon(vertices.constData() + 1, 3);
        }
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
    const double first = edge(vertices[0], vertices[1]);
    if (vertices.size() == 2)
        return first;
    if (vertices.size() == 4) {
        if (QPolygonF(vertices.sliced(1)).containsPoint(p, Qt::WindingFill))
            return 0;
        return std::min({first, edge(vertices[1], vertices[2]), edge(vertices[2], vertices[3]),
                         edge(vertices[3], vertices[1])});
    }
    return std::min({first, edge(vertices[1], vertices[2]), edge(vertices[2], vertices[0])});
}

bool Canvas::Fragment::read(const QJsonObject &item) {
    const auto box = item["bounds"].toArray();
    const auto shift = item["offset"].toArray();
    id = item["id"].toInteger();
    layer = item["layer"].toInt(-1);
    order = item["order"].toInteger(-1);
    point = item["point"].toObject();
    if (id <= 0 || !coordinates(box, 4) || !coordinates(shift, 2) || layer < 0 || layer > 3 || order < 0
        || (layer == 2) != !point.isEmpty())
        return false;
    bounds = QRectF(QPointF(box[0].toDouble(), box[1].toDouble()),
                    QPointF(box[2].toDouble(), box[3].toDouble()));
    offset = {shift[0].toDouble(), shift[1].toDouble()};
    if (layer == 3) {
        const auto label = item["label"].toObject();
        labelName = label["name"].toString();
        const auto anchor = label["anchor"].toArray();
        if (labelName.isEmpty() || !coordinates(anchor, 2) || !bounds.isValid())
            return false;
        labelAnchor = {anchor[0].toDouble(), anchor[1].toDouble()};
    }
    if (!item.contains("body"))
        return true;

    ink = std::make_unique<Ink>();
    if (layer != 3)
        return ink->readGeometry(item["body"].toObject(), layer);
    const auto body = item["body"].toString().toUtf8();
    ink->renderer = std::make_unique<QSvgRenderer>();
    return !body.isEmpty() && ink->renderer->load(
        R"(<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" )"
        R"(width="900" height="640" viewBox="0 0 900 640">)" + body + "</svg>");
}

void Canvas::Fragment::paint(QPainter &painter, const QRectF &paper, Highlight highlight, bool hovered) {
    const double zoom = paper.width() / 900;
    if (layer != 3) {
        // Keep the selection and construction rings visible over the hover wash.
        if (hovered) {
            if (layer == 2) {
                painter.setPen(Qt::NoPen);
                painter.setBrush(QColor(50, 101, 237, 60));
                const auto radius = ink->radius + halo / zoom;
                painter.drawEllipse(ink->vertices.front(), radius, radius);
            } else {
                painter.setBrush(Qt::NoBrush);
                painter.setPen(QPen(QColor(50, 101, 237, 33), ink->pen.widthF() + 6 / zoom,
                                    Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                ink->draw(painter);
            }
        }
        if (highlight != Highlight::Off) {
            painter.setBrush(Qt::NoBrush);
            if (layer == 2) {
                const bool selected = highlight == Highlight::Selected;
                const auto ring = ink->radius + (selected ? 3.5 : 2.5) / zoom;
                painter.setPen(QPen(QColor(50, 101, 237, selected ? 255 : 165), (selected ? 2 : 1.5) / zoom));
                painter.drawEllipse(ink->vertices.front(), ring, ring);
            } else {
                painter.setPen(QPen(QColor(50, 101, 237, 48), ink->pen.widthF() + 8 / zoom,
                                    Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                ink->draw(painter);
            }
        }
        painter.setPen(ink->pen);
        painter.setBrush(ink->fill);
        ink->draw(painter);
        return;
    }
    const QPointF topLeft = paper.topLeft() + bounds.topLeft() * zoom;
    if (hovered || highlight == Highlight::Selected) {
        const QRectF outline(topLeft, bounds.size() * zoom);
        painter.setPen(highlight == Highlight::Selected ? QColor(50, 101, 237, 180) : QColor(Qt::transparent));
        painter.setBrush(QColor(50, 101, 237, hovered ? 30 : 12));
        painter.drawRoundedRect(outline.adjusted(-3, -3, 3, 3), 4, 4);
    }

    // A wide formula at high magnification can dwarf the viewport. Render it
    // directly into the clipped painter instead of allocating a giant pixmap.
    const double ratio = painter.device()->devicePixelRatioF();
    const auto size = (bounds.size() * zoom + QSizeF(4, 4)) * ratio;
    if (size.width() > 4096 || size.height() > 4096 || size.width() * size.height() > 1024 * 1024) {
        ink->renderer->render(&painter, QRectF(paper.topLeft() + offset * zoom, paper.size()));
        return;
    }

    // Keep labels at the device resolution of this view. A move only changes
    // their origin. Resizing or moving between screens rerasterizes the SVG.
    const QPointF pad(2, 2);
    auto &label = ink->label;
    if (ink->labelZoom != zoom || label.devicePixelRatioF() != ratio) {
        label = QPixmap(qCeil(size.width()), qCeil(size.height()));
        label.setDevicePixelRatio(ratio);
        label.fill(Qt::transparent);
        QPainter glyphs(&label);
        ink->renderer->render(&glyphs, QRectF(pad + (offset - bounds.topLeft()) * zoom, paper.size()));
        ink->labelZoom = zoom;
    }
    painter.drawPixmap(topLeft - pad, label);
}

bool Canvas::display(const QJsonObject &scene) {
    const bool reset = scene["reset"].toBool();
    const auto nextSerial = scene["serial"].toInteger(-1);
    const auto focus = scene["center"].toArray();
    const double nextScale = scene["scale"].toDouble();
    if (!scene["reset"].isBool() || nextSerial < 0 || !coordinates(focus, 2) || nextScale <= 0
        || !scene["upsert"].isArray() || !scene["remove"].isArray())
        return false;
    if (!reset && (serial < 0 || scene["base"].toInteger(-1) != serial || nextSerial != serial + 1))
        return false;

    // Parse the entire patch before touching the last drawable frame.
    const auto upserts = scene["upsert"].toArray();
    const auto removed = scene["remove"].toArray();
    decltype(fragments) changes;
    changes.reserve(upserts.size());
    for (const auto entry : upserts) {
        const auto item = entry.toObject();
        const auto key = item["key"].toInteger(-1);
        auto [it, inserted] = changes.try_emplace(key);
        if (key < 0 || !inserted || !it->second.read(item))
            return false;
        if (!it->second.ink) {
            const auto old = fragments.find(key);
            if (reset || old == fragments.end() || old->second.layer != it->second.layer
                || old->second.id != it->second.id)
                return false;
        }
    }
    for (const auto value : removed) {
        const auto key = value.toInteger(-1);
        if (reset || !fragments.contains(key) || changes.contains(key))
            return false;
    }

    setHover(0);
    const auto paper = sheet();
    QRegion dirty;
    if (firstId) {
        dirty = selectionBounds();
        firstId = 0;
    }
    // Dense label changes can produce thousands of slivers. Keep the clip
    // simple once the region becomes more expensive than drawing its gaps.
    auto invalidate = [&](const Fragment &part) {
        dirty += inkRect(paper, part.bounds, highlight(part) != Highlight::Off);
        if (dirty.rectCount() > 32)
            dirty = QRegion(dirty.boundingRect());
    };
    bool reorder = reset || !removed.isEmpty();
    if (reset) {
        fragments.swap(changes);
        dirty += paper.toAlignedRect();
    } else {
        for (const auto value : removed) {
            auto old = fragments.extract(value.toInteger());
            if (!old.empty())
                invalidate(old.mapped());
        }
        for (auto &[key, next] : changes) {
            auto [it, inserted] = fragments.try_emplace(key);
            auto &current = it->second;
            if (!inserted) {
                invalidate(current);
                if (!next.ink)
                    next.ink = std::move(current.ink);
            }
            reorder |= inserted || current.layer != next.layer || current.order != next.order;
            invalidate(next);
            current = std::move(next);
        }
    }

    // Hash table rehashes preserve element addresses. Movement alone never needs a sort.
    if (reorder) {
        paintOrder.clear();
        paintOrder.reserve(fragments.size());
        for (auto &entry : fragments)
            paintOrder.push_back(&entry.second);
        std::sort(paintOrder.begin(), paintOrder.end(), [](const Fragment *a, const Fragment *b) {
            return std::tie(a->layer, a->order) < std::tie(b->layer, b->order);
        });
    }

    serial = nextSerial;
    scale = nextScale;
    center = {focus[0].toDouble(), focus[1].toDouble()};
    if (!dirty.isEmpty())
        update(dirty);
    return true;
}

QRectF Canvas::sheet() const {
    QSizeF size(900, 640);
    size.scale(width() - 40, height() - 40, Qt::KeepAspectRatio);
    QRectF paper({}, size * viewZoom);
    // Keep an edge reachable, even after a resize.
    const double xLimit = (width() + paper.width()) / 2 - 32;
    const double yLimit = (height() + paper.height()) / 2 - 32;
    paper.moveCenter(QRectF(rect()).center() + QPointF(std::clamp(viewShift.x(), -xLimit, xLimit),
                                                       std::clamp(viewShift.y(), -yLimit, yLimit)));
    return paper;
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

bool Canvas::canLabel(qint64 id) const {
    return std::any_of(paintOrder.begin(), paintOrder.end(), [id](const Fragment *part) {
        return part->id == id && part->layer == 3;
    });
}

Canvas::Highlight Canvas::highlight(const Fragment &part) const {
    if (part.id == selectedId || part.id == firstId)
        return Highlight::Selected;
    return part.layer == 2 && inputIds.contains(part.id) ? Highlight::Input : Highlight::Off;
}

QRegion Canvas::selectionBounds() const {
    QRegion bounds;
    const auto paper = sheet();
    for (const auto *part : paintOrder) {
        if (highlight(*part) != Highlight::Off)
            bounds += inkRect(paper, part->bounds, true);
    }
    return bounds;
}

void Canvas::setSelection(qint64 id, const QList<qint64> &inputs) {
    if (selectedId == id && inputIds == inputs)
        return;
    const auto old = selectionBounds();
    selectedId = id;
    inputIds = inputs;
    update(old | selectionBounds());
}

void Canvas::setHover(qint64 id) {
    if (!isEnabled() || !dragName.isEmpty() || spaceHeld || panButton != Qt::NoButton)
        id = 0;
    if (id == hoverId)
        return;
    const auto paper = sheet();
    QRegion dirty;
    for (const auto *part : paintOrder) {
        if (part->id == hoverId || part->id == id)
            dirty += inkRect(paper, part->bounds, true);
    }
    hoverId = id;
    update(dirty);
    emit hoverChanged(id);
}

void Canvas::paintEvent(QPaintEvent *event) {
    QPainter painter(this);
    const auto &dirty = event->region();
    painter.setClipRegion(dirty);
    const QRectF paper = sheet();
    if (!paper.contains(dirty.boundingRect())) {
        painter.fillRect(rect(), desk);
        painter.fillRect(paper.adjusted(-1, 0, 1, 4), QColor(24, 35, 60, 8));
        painter.fillRect(paper.translated(0, 2), QColor(24, 35, 60, 12));
    }
    painter.fillRect(paper, Qt::white);

    // Unchanged ink can still lie above or below a moved or deleted fragment.
    painter.save();
    painter.setClipRect(paper, Qt::IntersectClip);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.translate(paper.topLeft());
    painter.scale(paper.width() / 900, paper.width() / 900);
    bool labels = false;
    for (auto *part : paintOrder) {
        const auto mark = highlight(*part);
        const bool hovered = part->id == hoverId;
        if (!dirty.intersects(inkRect(paper, part->bounds, hovered || mark != Highlight::Off)))
            continue;
        if (part->layer == 3 && !labels) {
            painter.resetTransform();
            labels = true;
        }
        part->paint(painter, paper, mark, hovered);
    }
    painter.restore();
    painter.setPen(QColor("#dde1e8"));
    painter.drawRect(paper);
}

QPointF Canvas::toWidget(QPointF px) const {
    const QRectF paper = sheet();
    return paper.topLeft() + px * (paper.width() / 900);
}

const Canvas::Fragment *Canvas::hit(QPointF position, Tool mode) const {
    const auto paper = sheet();
    if (mode == Tool::Point || !paper.contains(position))
        return nullptr;
    const double zoom = paper.width() / 900;
    const auto p = (position - paper.topLeft()) / zoom;
    const Fragment *point = nullptr;
    const Fragment *label = nullptr;
    const Fragment *outline = nullptr;
    double pointDistance = std::max(12 / zoom, 9.);
    double outlineDistance = std::max(6 / zoom, 2.);
    for (const auto *part : paintOrder) {
        const auto &ink = *part->ink;
        if (part->layer == 3) {
            if (mode != Tool::Select)
                break;
            if (part->bounds.contains(p))
                label = part;
        } else if (part->layer == 2) {
            const double distance = QLineF(p, ink.vertices.front()).length();
            if (distance <= pointDistance) {
                pointDistance = distance;
                point = part;
            }
        } else if (mode == Tool::Select || (mode == Tool::Formula &&
                   (ink.vertices.size() == 2 || ink.vertices.size() == 4))) {
            if (!part->bounds.adjusted(-outlineDistance, -outlineDistance, outlineDistance,
                                       outlineDistance).contains(p))
                continue;
            const double distance = ink.outlineDistance(p);
            if (distance <= outlineDistance) {
                outlineDistance = distance;
                outline = part;
            }
        }
    }
    // At low zoom the point's hit halo can cover its entire label.
    if (label && (!point || pointDistance > point->ink->radius))
        return label;
    return point ? point : outline;
}

void Canvas::setTool(Tool next) {
    setHover(0);
    tool = next;
    if (firstId) {
        update(selectionBounds());
        firstId = 0;
    }
    unsetCursor();
    emit toolChanged();
}

QString Canvas::instruction() const {
    switch (tool) {
    case Tool::Select: return tr("Select an object. Drag a free point or a label to move it.");
    case Tool::Point: return tr("Click to place a point. Press Esc to return to Select.");
    case Tool::Segment:
    case Tool::Midpoint:
        return !firstId ? tr("Select the first point.") : tr("Select the second point. Press Esc to cancel.");
    case Tool::Circle:
        return !firstId ? tr("Select the center.") : tr("Select a point on the circle. Press Esc to cancel.");
    case Tool::Arrow:
        return !firstId ? tr("Select the tail of the arrow.") : tr("Select the tip of the arrow. Press Esc to cancel.");
    case Tool::Formula:
        return tr("Select a point, segment or arrow to attach a formula.");
    }
    Q_UNREACHABLE();
}

void Canvas::construct(const Fragment &part) {
    const auto name = part.point["name"].toString();
    emit selected(part.id);
    if (tool == Tool::Formula) {
        emit formulaRequested(part.id);
        return;
    }
    if (!firstId) {
        firstId = part.id;
        firstName = name;
        update(inkRect(sheet(), part.bounds, true));
        emit toolChanged();
        return;
    }
    if (firstId == part.id)
        return;
    const auto args = QString("(%1, %2)").arg(firstName, name);
    if (tool == Tool::Circle)
        emit add("c", "circle" + args);
    else if (tool == Tool::Segment)
        emit add("s", "segment" + args);
    else if (tool == Tool::Arrow)
        emit add("v", "arrow" + args);
    else
        emit add("M", "midpoint" + args);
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
            construct(*part);
        return;
    }
    if (part && (part->layer == 3 || part->point["free"].toBool())) {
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
            setCursor(!part ? Qt::ArrowCursor
                            : (part->layer == 3 || part->point["free"].toBool()) ? Qt::OpenHandCursor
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
    if (dragging)
        sendMove(event->position(), false);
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
