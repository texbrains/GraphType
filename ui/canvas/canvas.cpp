#include "canvas.h"

#include <QJsonArray>
#include <QPainter>
#include <QRegion>

#include <algorithm>
#include <tuple>

namespace {
bool coordinates(const QJsonArray &values, qsizetype size) {
    return values.size() == size && std::all_of(values.begin(), values.end(),
                                               [](const QJsonValue &v) { return v.isDouble(); });
}

bool validPoint(const QJsonObject &point) {
    return !point["name"].toString().isEmpty() && point["free"].isBool()
        && point["x"].isDouble() && point["y"].isDouble()
        && point["px"].isDouble() && point["py"].isDouble();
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
    if (body.contains("dash")) {
        QList<qreal> pattern;
        for (const auto entry : body["dash"].toArray()) {
            if (entry.toDouble() <= 0)
                return false;
            pattern.append(entry.toDouble() / width);
        }
        if (pattern.isEmpty() || pattern.size() % 2 != 0)
            return false;
        pen.setDashPattern(pattern);
    }
    if (body.contains("fill") && body["fill"].toString() != "none") {
        const auto shade = QColor::fromString(body["fill"].toString());
        if (!shade.isValid())
            return false;
        fill = QBrush(shade);
    }
    if (layer == 1) {
        if (body.contains("strokes")) {
            for (const auto line : body["strokes"].toArray()) {
                QPolygonF path;
                for (const auto point : line.toArray()) {
                    const auto pair = point.toArray();
                    if (!coordinates(pair, 2))
                        return false;
                    path << QPointF(pair[0].toDouble(), pair[1].toDouble());
                }
                if (path.size() < 2)
                    return false;
                strokes << path;
            }
            return !strokes.isEmpty();
        }
        const bool segment = body.contains("line");
        const bool arrow = body.contains("arrow");
        const auto coords = body[arrow ? "arrow" : segment ? "line" : "triangle"].toArray();
        if (!coordinates(coords, arrow ? 8 : segment ? 4 : 6))
            return false;
        for (int i = 0; i < coords.size(); i += 2)
            vertices << QPointF(coords[i].toDouble(), coords[i + 1].toDouble());
        if (arrow) {
            openHead = body["open"].toBool();
            if (body.contains("tail")) {
                const auto sides = body["tail"].toArray();
                if (!coordinates(sides, 4))
                    return false;
                tail << vertices.first() << QPointF(sides[0].toDouble(), sides[1].toDouble())
                     << QPointF(sides[2].toDouble(), sides[3].toDouble());
            }
        }
        return true;
    }
    const auto circle = body["circle"].toArray();
    if (!coordinates(circle, 3))
        return false;
    vertices << QPointF(circle[0].toDouble(), circle[1].toDouble());
    radius = circle[2].toDouble();
    return radius >= 0;
}

bool Canvas::Ink::readLabel(const QJsonArray &entries) {
    paths.reserve(entries.size());
    for (const auto entry : entries) {
        const auto object = entry.toObject();
        const auto commands = object["d"].toArray();
        const auto color = QColor::fromString(object["fill"].toString());
        if (!color.isValid() || commands.isEmpty() || commands.first().toInt(-1) != 0)
            return false;

        QPainterPath path;
        path.setFillRule(Qt::WindingFill);
        for (qsizetype i = 0; i < commands.size();) {
            const int op = commands[i++].toInt(-1);
            // Move, line, quadratic, cubic, close. Coordinates are already in page units.
            constexpr int counts[] = {2, 2, 4, 6, 0};
            if (op < 0 || op > 4 || commands.size() - i < counts[op])
                return false;
            double p[6];
            for (int j = 0; j < counts[op]; ++j) {
                if (!commands[i].isDouble())
                    return false;
                p[j] = commands[i++].toDouble();
            }
            switch (op) {
            case 0: path.moveTo(p[0], p[1]); break;
            case 1: path.lineTo(p[0], p[1]); break;
            case 2: path.quadTo(p[0], p[1], p[2], p[3]); break;
            case 3: path.cubicTo(p[0], p[1], p[2], p[3], p[4], p[5]); break;
            case 4: path.closeSubpath(); break;
            }
        }
        paths.push_back({std::move(path), color});
    }
    return !paths.empty();
}

bool Canvas::Fragment::read(const QJsonObject &item) {
    const auto box = item["bounds"].toArray();
    const auto shift = item["offset"].toArray();
    id = item["id"].toInteger();
    layer = item["layer"].toInt(-1);
    order = item["order"].toInteger(-1);
    locked = item["locked"].toBool();
    if (item.contains("opacity")) {
        opacity = item["opacity"].toDouble(-1);
        if (opacity < 0 || opacity > 1)
            return false;
    }
    point = item["point"].toObject();
    if (layer == 2) {
        name = point["name"].toString();
    } else if (layer < 2) {
        name = item["name"].toString();
        kind = item["kind"].toString();
        if (name.isEmpty() || kind.isEmpty())
            return false;
    }
    if (id <= 0 || !coordinates(box, 4) || !coordinates(shift, 2) || layer < 0 || layer > 3 || order < 0
        || !item["locked"].isBool() || (layer == 2 ? !validPoint(point) : !point.isEmpty()))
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
    return ink->readLabel(item["body"].toObject()["paths"].toArray());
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
    const bool replaceHidden = reset || scene.contains("hiddenPoints");
    decltype(hiddenPoints) nextHidden;
    if (replaceHidden) {
        if (!scene["hiddenPoints"].isArray())
            return false;
        for (const auto entry : scene["hiddenPoints"].toArray()) {
            const auto point = entry.toObject();
            const auto id = point["id"].toInteger();
            if (id <= 0 || !point["locked"].isBool() || !validPoint(point))
                return false;
            auto [it, inserted] = nextHidden.try_emplace(id);
            if (!inserted)
                return false;
            auto &handle = it->second;
            handle.id = id;
            handle.layer = 2;
            handle.locked = point["locked"].toBool();
            handle.point = point;
            handle.name = point["name"].toString();
            handle.bounds.moveCenter({point["px"].toDouble(), point["py"].toDouble()});
        }
    }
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
        it->second.key = key;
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
    auto dirty = handleBounds();
    if (!picks.isEmpty()) {
        dirty += selectionBounds();
        picks.clear();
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
            // Chart rows can share one declaration and layer. Match Rust's key order.
            return std::tie(a->layer, a->order, a->key) < std::tie(b->layer, b->order, b->key);
        });
    }

    serial = nextSerial;
    scale = nextScale;
    center = {focus[0].toDouble(), focus[1].toDouble()};
    if (replaceHidden)
        hiddenPoints.swap(nextHidden);
    dirty += handleBounds();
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

QPointF Canvas::toWidget(QPointF px) const {
    const QRectF paper = sheet();
    return paper.topLeft() + px * (paper.width() / 900);
}

bool Canvas::canLabel(qint64 id) const {
    return std::any_of(paintOrder.begin(), paintOrder.end(), [id](const Fragment *part) {
        return part->id == id && part->layer == 3;
    });
}

Canvas::Highlight Canvas::highlight(const Fragment &part) const {
    if (part.id == selectedId || hasPicked(part.id))
        return Highlight::Selected;
    return part.layer == 2 && inputIds.contains(part.id) ? Highlight::Input : Highlight::Off;
}

// A hidden input has no ink. Keep the parent selected while moving its handle,
// including previews in which the construction temporarily degenerates.
QList<const Canvas::Fragment *> Canvas::handles() const {
    QList<const Fragment *> result;
    if (!selectedId || inputIds.isEmpty() || hiddenPoints.empty())
        return result;
    for (auto id : inputIds) {
        const auto it = hiddenPoints.find(id);
        if (it == hiddenPoints.end() || !accepts(it->second, tool))
            continue;
        // Draw free inputs on top of read-only inputs when they coincide.
        if (it->second.draggable())
            result.append(&it->second);
        else
            result.prepend(&it->second);
    }
    return result;
}

QRectF Canvas::handleRect(const Fragment &handle) const {
    return {toWidget(handle.bounds.center()) - QPointF(6, 6), QSizeF(12, 12)};
}

QRegion Canvas::handleBounds() const {
    QRegion bounds;
    for (const auto *handle : handles()) {
        const auto box = handleRect(*handle).adjusted(-3, -3, 3, 3);
        bounds += box.intersected(rect()).toAlignedRect();
    }
    return bounds;
}

QRegion Canvas::selectionBounds() const {
    auto bounds = handleBounds();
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
    if (hiddenPoints.contains(hoverId))
        setHover(0);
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
    if (hiddenPoints.contains(hoverId) || hiddenPoints.contains(id))
        dirty += handleBounds();
    hoverId = id;
    update(dirty);
    emit hoverChanged(id);
}
