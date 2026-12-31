#include "canvas.h"

#include <QPaintEvent>
#include <QPainter>
#include <QPrinter>

#include <algorithm>

namespace {
constexpr int halo = 5; // Logical pixels independent of page zoom.
}

// Clip in page coordinates before converting large, off-page constructions to integers.
QRect Canvas::inkRect(const QRectF &paper, const QRectF &bounds, bool highlighted) {
    const double zoom = paper.width() / 900;
    const double pad = highlighted ? halo / zoom : 0;
    const auto clipped = bounds.adjusted(-pad, -pad, pad, pad).intersected(QRectF(0, 0, 900, 640));
    if (clipped.isEmpty())
        return {};
    const QRectF ink(paper.topLeft() + clipped.topLeft() * zoom, clipped.size() * zoom);
    return ink.toAlignedRect().adjusted(-2, -2, 2, 2);
}

void Canvas::Ink::draw(QPainter &painter) const {
    if (!strokes.isEmpty()) {
        for (const auto &path : strokes)
            painter.drawPolyline(path);
    } else if (vertices.size() == 1)
        painter.drawEllipse(vertices.front(), radius, radius);
    else if (vertices.size() == 3)
        painter.drawPolygon(vertices);
    else {
        painter.drawLine(vertices[0], vertices[1]);
        if (vertices.size() == 4) {
            if (openHead) {
                auto solid = painter.pen();
                solid.setStyle(Qt::SolidLine);
                painter.setPen(solid);
                painter.drawPolyline(QPolygonF{vertices[2], vertices[1], vertices[3]});
                return;
            }
            painter.setBrush(painter.pen().color());
            painter.setPen(Qt::NoPen);
            painter.drawPolygon(vertices.constData() + 1, 3);
            if (!tail.isEmpty())
                painter.drawPolygon(tail);
        }
    }
}

void Canvas::Ink::drawLabel(QPainter &painter, QPointF origin, double zoom) const {
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing);
    painter.translate(origin);
    painter.scale(zoom, zoom);
    for (const auto &[path, color] : paths)
        painter.fillPath(path, color);
    painter.restore();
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
        if (opacity != 1)
            painter.setOpacity(opacity);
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
    if (opacity != 1)
        painter.setOpacity(opacity);
    const double ratio = painter.device()->devicePixelRatioF();
    const auto size = (bounds.size() * zoom + QSizeF(4, 4)) * ratio;
    if (size.width() > 4096 || size.height() > 4096 || size.width() * size.height() > 1024 * 1024) {
        ink->drawLabel(painter, paper.topLeft() + offset * zoom, zoom);
        return;
    }

    // Keep labels at the device resolution of this view. A move only changes
    // their origin. Resizing or moving between screens rerasterizes the paths.
    const QPointF pad(2, 2);
    auto &label = ink->label;
    if (ink->labelZoom != zoom || label.devicePixelRatioF() != ratio) {
        label = QPixmap(qCeil(size.width()), qCeil(size.height()));
        label.setDevicePixelRatio(ratio);
        label.fill(Qt::transparent);
        QPainter glyphs(&label);
        ink->drawLabel(glyphs, pad + (offset - bounds.topLeft()) * zoom, zoom);
        ink->labelZoom = zoom;
    }
    painter.drawPixmap(topLeft - pad, label);
}

bool Canvas::printPage(QPrinter &printer) const {
    QPainter painter;
    if (!painter.begin(&printer))
        return false;

    // The print device's origin is the printable area's top left. Never print
    // viewport transforms, selection handles or the screen-resolution label cache.
    const auto page = printer.pageRect(QPrinter::DevicePixel);
    const double fit = std::min(page.width() / 900., page.height() / 640.);
    painter.translate((page.width() - 900 * fit) / 2, (page.height() - 640 * fit) / 2);
    painter.scale(fit, fit);
    painter.setClipRect(QRectF(0, 0, 900, 640));
    painter.setRenderHint(QPainter::Antialiasing);
    for (const auto *part : paintOrder) {
        painter.setOpacity(part->opacity);
        if (part->layer == 3) {
            part->ink->drawLabel(painter, part->offset, 1.);
        } else {
            painter.setPen(part->ink->pen);
            painter.setBrush(part->ink->fill);
            part->ink->draw(painter);
        }
    }
    return painter.end() && printer.printerState() != QPrinter::Error
           && printer.printerState() != QPrinter::Aborted;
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
        if (part->opacity != 1)
            painter.setOpacity(1);
    }
    painter.resetTransform();
    for (const auto *handle : handles()) {
        const auto box = handleRect(*handle);
        if (!box.intersects(rect()))
            continue;
        const bool hovered = hoverId == handle->id || hasPicked(handle->id);
        const auto color = handle->draggable() ? QColor("#3265ed") : QColor("#747c90");
        painter.setPen(QPen(color, hovered ? 2.5 : 1.5));
        painter.setBrush(hovered ? QColor("#dbe7ff") : QColor(Qt::white));
        painter.drawRoundedRect(box, 3, 3);
    }
    painter.restore();
    painter.setPen(QColor("#dde1e8"));
    painter.drawRect(paper);
}
