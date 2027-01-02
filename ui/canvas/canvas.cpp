#include "canvas.h"
#include "theme.h"

#include <QJsonArray>
#include <QPainter>
#include <QRegion>

#include <algorithm>
#include <cmath>
#include <tuple>

using namespace Qt::StringLiterals;

namespace {
bool coordinates(const QJsonArray &values, qsizetype size) {
    return values.size() == size && std::all_of(values.begin(), values.end(),
                                               [](const QJsonValue &v) { return v.isDouble(); });
}

bool validPoint(const QJsonObject &point, QStringView name) {
    return !name.isEmpty() && point["free"_L1].isBool()
        && point["x"_L1].isDouble() && point["y"_L1].isDouble()
        && point["px"_L1].isDouble() && point["py"_L1].isDouble();
}
}

Canvas::Canvas(QWidget *parent) : QWidget(parent) {
    drawingPreviewTimer.setSingleShot(true);
    drawingPreviewTimer.setInterval(45);
    connect(&drawingPreviewTimer,&QTimer::timeout,this,[this] {
        if(!drawing.previewRequest.isEmpty()&&!drawing.awaiting)
            emit drawingPreviewRequested(drawingPreviewToken,drawing.previewRequest);
    });

    setMouseTracking(true);
    setFocusPolicy(Qt::StrongFocus);
    setMinimumSize(350, 300);
    auto refreshDesk = [this] {
        QPixmap tile(16, 16);
        tile.fill(Theme::colors().desk);
        QPainter dots(&tile);
        dots.setPen(Theme::colors().deskDot);
        dots.drawPoint(8, 8);
        dots.end();
        desk.setTexture(tile);
        update();
    };
    refreshDesk();
    connect(&Theme::controller(), &Theme::Controller::changed, this, refreshDesk);
}

bool Canvas::Ink::readGeometry(const QJsonObject &body, int layer) {
    const auto stroke = QColor::fromString(body["stroke"_L1].toString());
    const auto width = body["width"_L1].toDouble();
    if (!stroke.isValid() || width <= 0)
        return false;
    pen = QPen(stroke, width, Qt::SolidLine, Qt::FlatCap, Qt::RoundJoin);
    if (const auto dash = body["dash"_L1]; !dash.isUndefined()) {
        QList<qreal> pattern;
        for (const auto entry : dash.toArray()) {
            if (entry.toDouble() <= 0)
                return false;
            pattern.append(entry.toDouble() / width);
        }
        if (pattern.isEmpty() || pattern.size() % 2 != 0)
            return false;
        pen.setDashPattern(pattern);
    }
    if (const auto value = body["fill"_L1]; !value.isUndefined()) {
        const auto color = value.toString();
        if (color != "none") {
            const auto shade = QColor::fromString(color);
            if (!shade.isValid())
                return false;
            fill = QBrush(shade);
        }
    }
    if (const auto commands=body["path"_L1];!commands.isUndefined()) {
        region=body["region"_L1].toBool(false);
        if(!commands.isArray() || (region?layer!=0:layer!=1)) return false;
        const auto values=commands.toArray();
        const int maximum=region?4*8192:3+8192*7+1;
        if(values.size()<6||values.size()>maximum||values[0].toDouble(-1)!=0.)return false;
        geometryPath.setFillRule(Qt::WindingFill);
        bool started=false,closed=false;
        int segments=0,subsegments=0,edges=0;
        QPolygonF ring;
        for(qsizetype i=0;i<values.size();) {
            const auto opValue=values[i++];
            const int op=opValue.toInt(-1);
            constexpr int counts[]={2,2,4,6,0};
            if(op<0||op>4||!opValue.isDouble()||opValue.toDouble()!=op||
               values.size()-i<counts[op])return false;
            if(op==0) {
                if(started && (!region||!closed))return false;
                started=true;closed=false;subsegments=0;ring.clear();
            } else if(!started||closed||(region&&(op==2||op==3)))return false;
            double p[6]{};
            for(int j=0;j<counts[op];++j){
                if(!values[i].isDouble()||!std::isfinite(values[i].toDouble()))return false;
                p[j]=values[i++].toDouble();
            }
            switch(op){
            case 0: geometryPath.moveTo(p[0],p[1]);if(region)ring<<QPointF(p[0],p[1]);break;
            case 1: geometryPath.lineTo(p[0],p[1]);if(region)ring<<QPointF(p[0],p[1]);++segments;++subsegments;++edges;break;
            case 2:
                controlGuides.append(QLineF(geometryPath.currentPosition(),QPointF(p[0],p[1])));
                controlGuides.append(QLineF(QPointF(p[0],p[1]),QPointF(p[2],p[3])));
                geometryPath.quadTo(p[0],p[1],p[2],p[3]);++segments;++subsegments;break;
            case 3:
                controlGuides.append(QLineF(geometryPath.currentPosition(),QPointF(p[0],p[1])));
                controlGuides.append(QLineF(QPointF(p[2],p[3]),QPointF(p[4],p[5])));
                geometryPath.cubicTo(p[0],p[1],p[2],p[3],p[4],p[5]);++segments;++subsegments;break;
            case 4:
                if(subsegments<(region?2:1))return false;
                geometryPath.closeSubpath();closed=true;
                if(region){ring<<ring.front();strokes<<ring;++edges;}
                break;
            }
        }
        return !geometryPath.isEmpty() && (region?(closed&&edges<=8192):
            segments>0&&segments<=8192&&(closed||fill.style()==Qt::NoBrush));
    }
    if(layer==1) {
        if (const auto lines = body["strokes"_L1]; !lines.isUndefined()) {
            for (const auto line : lines.toArray()) {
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
        const bool segment = body.contains("line"_L1);
        const bool arrow = body.contains("arrow"_L1);
        const auto coords = body[arrow ? "arrow"_L1 : segment ? "line"_L1 : "triangle"_L1].toArray();
        if (!coordinates(coords, arrow ? 8 : segment ? 4 : 6))
            return false;
        for (int i = 0; i < coords.size(); i += 2)
            vertices << QPointF(coords[i].toDouble(), coords[i + 1].toDouble());
        if (arrow) {
            openHead = body["open"_L1].toBool();
            if (const auto tailValue = body["tail"_L1]; !tailValue.isUndefined()) {
                const auto sides = tailValue.toArray();
                if (!coordinates(sides, 4))
                    return false;
                tail << vertices.first() << QPointF(sides[0].toDouble(), sides[1].toDouble())
                     << QPointF(sides[2].toDouble(), sides[3].toDouble());
            }
        }
        return true;
    }
    const auto circle = body["circle"_L1].toArray();
    if (!coordinates(circle, 3))
        return false;
    vertices << QPointF(circle[0].toDouble(), circle[1].toDouble());
    radius = circle[2].toDouble();
    return radius >= 0;
}

bool Canvas::Ink::readLabel(const QJsonArray &entries) {
    return readLabelPaths(entries, paths);
}

bool Canvas::Fragment::read(const QJsonObject &item) {
    const auto box = item["bounds"_L1].toArray();
    const auto shift = item["offset"_L1].toArray();
    id = item["id"_L1].toInteger();
    layer = item["layer"_L1].toInt(-1);
    order = item["order"_L1].toInteger(-1);
    locked = item["locked"_L1].toBool();
    infinite = item["infinite"_L1].toBool();
    auto readOpacity = [&](QLatin1StringView field, double &target) {
        const auto value = item[field];
        if (value.isUndefined())
            return true;
        target = value.toDouble(-1);
        return target >= 0 && target <= 1;
    };
    if (!readOpacity("opacity"_L1, opacity) || !readOpacity("fillOpacity"_L1, fillOpacity)
        || !readOpacity("strokeOpacity"_L1, strokeOpacity))
        return false;

    kind = item["kind"_L1].toString();
    point = item["point"_L1].toObject();
    if (layer == 2) {
        name = point["name"_L1].toString();
    } else if (layer < 2) {
        name = item["name"_L1].toString();
        if (name.isEmpty() || kind.isEmpty())
            return false;
    }
    if (id <= 0 || !coordinates(box, 4) || !coordinates(shift, 2) || layer < 0 || layer > 3 || order < 0
        || !item["locked"_L1].isBool() || (layer == 2 ? !validPoint(point, name) : !point.isEmpty()))
        return false;
    bounds = QRectF(QPointF(box[0].toDouble(), box[1].toDouble()),
                    QPointF(box[2].toDouble(), box[3].toDouble()));
    offset = {shift[0].toDouble(), shift[1].toDouble()};
    if (layer == 3) {
        const auto label = item["label"_L1].toObject();
        labelName = label["name"_L1].toString();
        const auto anchor = label["anchor"_L1].toArray();
        if (labelName.isEmpty() || !coordinates(anchor, 2) || !bounds.isValid())
            return false;
        labelAnchor = {anchor[0].toDouble(), anchor[1].toDouble()};
    }
    const auto body = item["body"_L1];
    if (body.isUndefined())
        return true;

    ink = std::make_unique<Ink>();
    if (layer != 3)
        return ink->readGeometry(body.toObject(), layer)
               && (!infinite || (layer == 1 && ink->vertices.size() == 2
                                  && ink->vertices[0] != ink->vertices[1]));
    return ink->readLabel(body.toObject()["paths"_L1].toArray());
}

bool Canvas::display(const QJsonObject &scene) {
    Profile::Span elapsed("qt_canvas_display");
    Profile::Span parsing("qt_frame_decode");
    const bool reset = scene["reset"_L1].toBool();
    const auto nextSerial = scene["serial"_L1].toInteger(-1);
    const auto focus = scene["center"_L1].toArray();
    const double nextScale = scene["scale"_L1].toDouble();
    const auto contentValue = scene["contentBounds"_L1];
    const auto content = contentValue.toArray();
    if (!contentValue.isUndefined() && !coordinates(content, 4))
        return false;
    const auto upsertValue = scene["upsert"_L1];
    const auto removeValue = scene["remove"_L1];
    if (!scene["reset"_L1].isBool() || nextSerial < 0 || !coordinates(focus, 2) || nextScale <= 0
        || !upsertValue.isArray() || !removeValue.isArray())
        return false;
    if (!reset && (serial < 0 || scene["base"_L1].toInteger(-1) != serial || nextSerial != serial + 1))
        return false;

    // Parse the entire patch before touching the last drawable frame.
    const auto hiddenValue = scene["hiddenPoints"_L1];
    const bool replaceHidden = reset || !hiddenValue.isUndefined();
    decltype(hiddenPoints) nextHidden;
    if (replaceHidden) {
        if (!hiddenValue.isArray())
            return false;
        for (const auto entry : hiddenValue.toArray()) {
            const auto point = entry.toObject();
            const auto id = point["id"_L1].toInteger();
            const auto name = point["name"_L1].toString();
            if (id <= 0 || !point["locked"_L1].isBool() || !validPoint(point, name))
                return false;
            auto [it, inserted] = nextHidden.try_emplace(id);
            if (!inserted)
                return false;
            auto &handle = it->second;
            handle.id = id;
            handle.layer = 2;
            handle.locked = point["locked"_L1].toBool();
            handle.point = point;
            handle.name = name;
            handle.bounds.moveCenter({point["px"_L1].toDouble(), point["py"_L1].toDouble()});
        }
    }
    const auto upserts = upsertValue.toArray();
    const auto removed = removeValue.toArray();
    decltype(fragments) changes;
    changes.reserve(upserts.size());
    for (const auto entry : upserts) {
        const auto item = entry.toObject();
        const auto key = item["key"_L1].toInteger(-1);
        auto [it, inserted] = changes.try_emplace(key);
        if (key < 0 || !inserted || !it->second.read(item))
            return false;
        it->second.key = key;
        if (!it->second.ink) {
            const auto old = fragments.find(key);
            if (reset || old == fragments.end() || old->second.layer != it->second.layer
                || old->second.id != it->second.id || old->second.infinite != it->second.infinite)
                return false;
        }
    }
    for (const auto value : removed) {
        const auto key = value.toInteger(-1);
        if (reset || !fragments.contains(key) || changes.contains(key))
            return false;
    }

    parsing.finish(upserts.size());
    Profile::Span merging("qt_frame_merge");
    if (!content.isEmpty()) {
        const QRectF next(QPointF(content[0].toDouble(), content[1].toDouble()),
                          QPointF(content[2].toDouble(), content[3].toDouble()));
        if (!next.isValid())
            return false;
        contentRegion = next;
    }
    if(dragName.isEmpty())clearSnap();
    setHover(0);
    const auto paper = sheet();
    auto dirty = handleBounds();
    if (directTool(tool)) clearDrawing();
    // Dense label changes can produce thousands of slivers. Keep the clip
    // simple once the region becomes more expensive than drawing its gaps.
    auto invalidate = [&](const Fragment &part) {
        dirty += inkRect(paper, part, highlight(part) != Highlight::Off);
        if (dirty.rectCount() > 32)
            dirty = QRegion(dirty.boundingRect());
    };
    bool reorder = reset || !removed.isEmpty();
    if (reset) {
        fragments.swap(changes);
        dirty += rect();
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

    // Source edits or an explicit paper refit can change the reference frame.
    // Keep the free camera's world-space center and magnification unchanged;
    // paper preview instead follows the new paper composition.
    const QPointF nextCenter(focus[0].toDouble(), focus[1].toDouble());
    if (!reset && scale > 0 && (scale != nextScale || center != nextCenter)) {
        const double base = paper.width() / (900. * viewZoom);
        auto remap = [&](double &zoom, QPointF &shift) {
            const double length = base * zoom * scale;
            const QPointF world = center - QPointF(shift.x(), -shift.y()) / length;
            zoom = std::clamp(zoom * scale / nextScale, 0.001, 64.);
            const auto delta = (nextCenter - world) * (base * zoom * nextScale);
            shift = {delta.x(), -delta.y()};
        };
        if (paperPreview)
            remap(freeViewZoom, freeViewShift);
        else {
            remap(viewZoom, viewShift);
            emit zoomChanged(viewZoom);
            dirty += rect();
        }
    }
    serial = nextSerial;
    scale = nextScale;
    center = nextCenter;
    if (replaceHidden)
        hiddenPoints.swap(nextHidden);
    dirty += handleBounds();
    if (Profile::enabled()) {
        paintTrace = Profile::current();
        paintTrace.frame = nextSerial;
    }
    if (!dirty.isEmpty())
        update(dirty);
    merging.finish(dirty.rectCount());
    return true;
}

QRectF Canvas::sheet() const {
    QSizeF size(900, 640);
    size.scale(width() - 40, height() - 40, Qt::KeepAspectRatio);
    QRectF paper({}, size * viewZoom);
    // Page coordinates provide a stable reference scale and origin, not a boundary.
    paper.moveCenter(QRectF(rect()).center() + viewShift);
    return paper;
}

QPointF Canvas::toWidget(QPointF px) const {
    const QRectF paper = sheet();
    return paper.topLeft() + px * (paper.width() / 900);
}

bool Canvas::canLabel(qint64 id) const {
    return std::any_of(paintOrder.begin(), paintOrder.end(), [id](const Fragment *part) {
        return part->id == id && part->layer == 3 && part->kind != "axis" && part->kind != "coords";
    });
}

Canvas::Highlight Canvas::highlight(const Fragment &part) const {
    if (selectionIds.contains(part.id) || hasPicked(part.id))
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
            bounds += inkRect(paper, *part, true);
    }
    return bounds;
}

void Canvas::setSelection(qint64 id, const QList<qint64> &inputs) {
    setSelectionSet(id ? QList<qint64>{id} : QList<qint64>{}, id, inputs);
}

void Canvas::setSelectionSet(const QList<qint64> &ids, qint64 primary, const QList<qint64> &inputs) {
    if (selection == ids && selectedId == primary && inputIds == inputs)
        return;
    if (hiddenPoints.contains(hoverId))
        setHover(0);
    const auto old = selectionBounds();
    selection = ids;
    selectionIds = QSet<qint64>(ids.begin(), ids.end());
    selectedId = primary;
    inputIds = ids.size() == 1 ? inputs : QList<qint64>{};
    update(old | selectionBounds());
}

QList<qint64> Canvas::visibleObjectIds() const {
    QList<qint64> ids;
    QSet<qint64> seen;
    for (const auto *part : paintOrder)
        if (part->visibleInk() && !seen.contains(part->id)) {
            seen.insert(part->id);
            ids.append(part->id);
        }
    return ids;
}

QPointF Canvas::worldDelta(QPointF pixels) const {
    if (scale <= 0)
        return {};
    return QPointF(pixels.x(), -pixels.y()) / (sheet().width() / 900. * scale);
}

void Canvas::revealObjects(const QList<qint64> &ids) {
    if (paperPreview || ids.isEmpty())
        return;
    const QSet<qint64> wanted(ids.begin(), ids.end());
    QRectF bounds;
    for (const auto *part : paintOrder) {
        if (wanted.contains(part->id) && !part->infinite)
            bounds = bounds.isNull() ? part->bounds : bounds.united(part->bounds);
    }
    if (bounds.isValid() && !visibleBounds().intersects(bounds)) {
        viewShift += QRectF(rect()).center() - toWidget(bounds.center());
        update();
    }
}

void Canvas::setHover(qint64 id) {
    if (!isEnabled() || !dragName.isEmpty() || marquee || spaceHeld || panButton != Qt::NoButton)
        id = 0;
    if (id == hoverId)
        return;
    const auto paper = sheet();
    QRegion dirty;
    for (const auto *part : paintOrder) {
        if (part->id == hoverId || part->id == id)
            dirty += inkRect(paper, *part, true);
    }
    if (hiddenPoints.contains(hoverId) || hiddenPoints.contains(id))
        dirty += handleBounds();
    hoverId = id;
    update(dirty);
    emit hoverChanged(id);
}
