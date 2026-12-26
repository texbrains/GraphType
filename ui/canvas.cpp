#include "canvas.h"

#include <QApplication>
#include <QJsonArray>
#include <QLineF>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QRegion>

#include <algorithm>
#include <tuple>

namespace {
QPointF positionOf(const QJsonObject &point) {
    return {point["px"].toDouble(), point["py"].toDouble()};
}

// Clip in page coordinates before converting large, off-page constructions to integers.
QRect inkRect(const QRectF &paper, const QRectF &bounds) {
    const auto clipped = bounds.intersected(QRectF(0, 0, 900, 640));
    if (clipped.isEmpty())
        return {};
    const double zoom = paper.width() / 900;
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
    setMinimumSize(350, 300);
}

bool Canvas::Ink::readGeometry(const QJsonObject &body, int layer) {
    const auto stroke = QColor::fromString(body["stroke"].toString());
    const auto width = body["width"].toDouble();
    if (!stroke.isValid() || width <= 0)
        return false;
    pen = QPen(stroke, width, Qt::SolidLine, Qt::FlatCap, Qt::RoundJoin);
    if (layer == 1) {
        const bool segment = body.contains("line");
        const auto coords = body[segment ? "line" : "triangle"].toArray();
        if (!coordinates(coords, segment ? 4 : 6))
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

bool Canvas::Fragment::read(const QJsonObject &item) {
    const auto box = item["bounds"].toArray();
    const auto shift = item["offset"].toArray();
    layer = item["layer"].toInt(-1);
    order = item["order"].toInteger(-1);
    point = item["point"].toObject();
    if (!coordinates(box, 4) || !coordinates(shift, 2) || layer < 0 || layer > 3 || order < 0
        || (layer == 2) != !point.isEmpty())
        return false;
    bounds = QRectF(QPointF(box[0].toDouble(), box[1].toDouble()),
                    QPointF(box[2].toDouble(), box[3].toDouble()));
    offset = {shift[0].toDouble(), shift[1].toDouble()};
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

void Canvas::Fragment::paint(QPainter &painter, const QRectF &paper) {
    if (layer != 3) {
        painter.setPen(ink->pen);
        painter.setBrush(ink->fill);
        const auto &vertices = ink->vertices;
        if (vertices.size() == 1)
            painter.drawEllipse(vertices.front(), ink->radius, ink->radius);
        else if (vertices.size() == 2)
            painter.drawLine(vertices[0], vertices[1]);
        else
            painter.drawPolygon(vertices);
        return;
    }
    // Keep labels at the device resolution of this view. A move only changes
    // their origin. Resizing or moving between screens rerasterizes the SVG.
    const double zoom = paper.width() / 900;
    const double ratio = painter.device()->devicePixelRatioF();
    const QPointF pad(2, 2);
    auto &label = ink->label;
    if (ink->labelZoom != zoom || label.devicePixelRatioF() != ratio) {
        const auto size = (bounds.size() * zoom + QSizeF(4, 4)) * ratio;
        label = QPixmap(qCeil(size.width()), qCeil(size.height()));
        label.setDevicePixelRatio(ratio);
        label.fill(Qt::transparent);
        QPainter glyphs(&label);
        ink->renderer->render(&glyphs, QRectF(pad + (offset - bounds.topLeft()) * zoom, paper.size()));
        ink->labelZoom = zoom;
    }
    painter.drawPixmap(paper.topLeft() + bounds.topLeft() * zoom - pad, label);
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
            if (reset || old == fragments.end() || old->second.layer != it->second.layer)
                return false;
        }
    }
    for (const auto value : removed) {
        const auto key = value.toInteger(-1);
        if (reset || !fragments.contains(key) || changes.contains(key))
            return false;
    }

    const auto paper = sheet();
    QRegion dirty{markerBounds()};
    // Dense label changes can produce thousands of slivers. Keep the clip
    // simple once the region becomes more expensive than drawing its gaps.
    auto invalidate = [&](const QRectF &bounds) {
        dirty += inkRect(paper, bounds);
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
                invalidate(old.mapped().bounds);
        }
        for (auto &[key, next] : changes) {
            auto [it, inserted] = fragments.try_emplace(key);
            auto &current = it->second;
            if (!inserted) {
                invalidate(current.bounds);
                if (!next.ink)
                    next.ink = std::move(current.ink);
            }
            reorder |= inserted || current.layer != next.layer || current.order != next.order;
            invalidate(next.bounds);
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
    first = {};
    if (!dirty.isEmpty())
        update(dirty);
    return true;
}

QRectF Canvas::sheet() const {
    QSizeF size(900, 640);
    size.scale(width() - 40, height() - 40, Qt::KeepAspectRatio);
    QRectF paper({}, size);
    paper.moveCenter(QRectF(rect()).center());
    return paper;
}

QRect Canvas::markerBounds() const {
    if (first.isEmpty())
        return {};
    return QRectF(toWidget(positionOf(first)) - QPointF(13, 13), QSizeF(26, 26)).toAlignedRect();
}

void Canvas::paintEvent(QPaintEvent *event) {
    QPainter painter(this);
    const auto &dirty = event->region();
    painter.setClipRegion(dirty);
    painter.fillRect(rect(), QColor("#edf1f5"));
    const QRectF paper = sheet();
    painter.fillRect(paper.translated(0, 3), QColor("#dfe5ec"));
    painter.fillRect(paper, Qt::white);

    // Unchanged ink can still lie above or below a moved or deleted fragment.
    painter.save();
    painter.setClipRect(paper, Qt::IntersectClip);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.translate(paper.topLeft());
    painter.scale(paper.width() / 900, paper.width() / 900);
    bool labels = false;
    for (auto *part : paintOrder) {
        if (!dirty.intersects(inkRect(paper, part->bounds)))
            continue;
        if (part->layer == 3 && !labels) {
            painter.resetTransform();
            labels = true;
        }
        part->paint(painter, paper);
    }
    painter.restore();
    if (!first.isEmpty() && dirty.intersects(markerBounds())) {
        painter.save();
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setPen(QPen(QColor("#16897e"), 2));
        painter.drawEllipse(toWidget(positionOf(first)), 11, 11);
        painter.restore();
    }
    painter.setPen(QColor("#d6dee8"));
    painter.drawRect(paper);
}

QPointF Canvas::toWidget(QPointF px) const {
    const QRectF paper = sheet();
    return paper.topLeft() + px * (paper.width() / 900);
}

QJsonObject Canvas::hit(QPointF position) const {
    QJsonObject nearest;
    double radius = 12;
    const auto paper = sheet();
    const double zoom = paper.width() / 900;
    for (const auto *part : paintOrder) {
        if (part->point.isEmpty())
            continue;
        const auto &point = part->point;
        const auto location = paper.topLeft() + positionOf(point) * zoom;
        const double distance = QLineF(position, location).length();
        if (distance <= radius) {
            radius = distance;
            nearest = point;
        }
    }
    return nearest;
}

void Canvas::setTool(Tool next) {
    tool = next;
    if (!first.isEmpty())
        update(markerBounds());
    first = {};
    unsetCursor();
    emit toolChanged();
}

QString Canvas::instruction() const {
    switch (tool) {
    case Tool::Select: return tr("Drag a free point to adjust the drawing. Choose Point to add one.");
    case Tool::Point: return tr("Click to place a point. Press Esc to return to Select.");
    case Tool::Segment:
    case Tool::Midpoint:
        return first.isEmpty() ? tr("Select the first point.") : tr("Select the second point. Press Esc to cancel.");
    case Tool::Circle:
        return first.isEmpty() ? tr("Select the center.") : tr("Select a point on the circle. Press Esc to cancel.");
    }
    Q_UNREACHABLE();
}

void Canvas::construct(const QJsonObject &point) {
    if (point.isEmpty())
        return;
    const auto name = point["name"].toString();
    emit selected(name);
    if (first.isEmpty()) {
        first = point;
        update(markerBounds());
        emit toolChanged();
        return;
    }
    if (first["name"] == name)
        return;
    const auto args = QString("(%1, %2)").arg(first["name"].toString(), name);
    if (tool == Tool::Circle)
        emit add("c", "circle" + args);
    else if (tool == Tool::Segment)
        emit add("s", "segment" + args);
    else
        emit add("M", "midpoint" + args);
}

void Canvas::mousePressEvent(QMouseEvent *event) {
    if (event->button() != Qt::LeftButton)
        return;
    origin = event->position();
    const auto paper = sheet();
    if (!paper.contains(origin))
        return;
    if (tool == Tool::Point) {
        const auto offset = (origin - paper.center()) * (900.0 / paper.width() / scale);
        emit add({}, QString("(%1, %2)").arg(center.x() + offset.x(), 0, 'g', 12)
                                        .arg(center.y() - offset.y(), 0, 'g', 12));
        return;
    }
    const auto point = hit(origin);
    if (tool != Tool::Select) {
        construct(point);
        return;
    }
    if (point.isEmpty())
        return;
    if (!point["free"].toBool()) {
        emit selected(point["name"].toString());
        return;
    }
    anchor = point;
    pixelsPerUnit = scale * sheet().width() / 900;
    setCursor(Qt::ClosedHandCursor);
    emit selected(anchor["name"].toString());
}

void Canvas::sendMove(QPointF position, bool preview) {
    const QPointF delta = (position - origin) / pixelsPerUnit;
    emit moved(anchor["name"].toString(), anchor["x"].toDouble() + delta.x(),
               anchor["y"].toDouble() - delta.y(), preview);
}

void Canvas::mouseMoveEvent(QMouseEvent *event) {
    if (anchor.isEmpty()) {
        if (tool == Tool::Select)
            setCursor(hit(event->position())["free"].toBool() ? Qt::OpenHandCursor : Qt::ArrowCursor);
        else
            setCursor(Qt::CrossCursor);
        return;
    }
    if (!dragging && (event->position() - origin).manhattanLength() < QApplication::startDragDistance())
        return;
    dragging = true;
    sendMove(event->position(), true);
}

void Canvas::mouseReleaseEvent(QMouseEvent *event) {
    if (event->button() != Qt::LeftButton)
        return;
    if (dragging)
        sendMove(event->position(), false);
    dragging = false;
    anchor = {};
    unsetCursor();
}
