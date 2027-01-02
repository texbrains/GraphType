#include "canvas.h"
#include "theme.h"
#include "paper_chrome.h"

#include <QPaintEvent>
#include <QPainter>
#include <QPrinter>

#include <algorithm>
#include <cmath>
#include <limits>

namespace {
constexpr int halo = 5; // Logical pixels independent of page zoom.
}

// Slab intersection in page coordinates. Draw only the current viewport or
// selected publication region; an infinite line never acquires arbitrary endpoints.
QLineF Canvas::Ink::lineIn(const QRectF &clip) const {
    if (!clip.isValid() || vertices.size() != 2)
        return {};
    const auto a = vertices[0];
    auto d = vertices[1] - a;
    const double length = std::hypot(d.x(), d.y());
    if (!std::isfinite(length) || length == 0.)
        return {};
    d /= length;
    double lo = -std::numeric_limits<double>::infinity(), hi = -lo;
    auto intersect = [&](double origin, double delta, double min, double max) {
        if (delta == 0.)
            return origin >= min && origin <= max;
        const double p = (min - origin) / delta, q = (max - origin) / delta;
        lo = std::max(lo, std::min(p, q));
        hi = std::min(hi, std::max(p, q));
        return lo < hi;
    };
    if (!intersect(a.x(), d.x(), clip.left(), clip.right())
        || !intersect(a.y(), d.y(), clip.top(), clip.bottom()))
        return {};
    auto at = [&](double t) {
        return QPointF(std::clamp(std::fma(t, d.x(), a.x()), clip.left(), clip.right()),
                       std::clamp(std::fma(t, d.y(), a.y()), clip.top(), clip.bottom()));
    };
    return {at(lo), at(hi)};
}

// Clip before converting very distant coordinates to integers.
QRect Canvas::inkRect(const QRectF &paper, const Fragment &part, bool highlighted) const {
    const double zoom = paper.width() / 900;
    const double pad = highlighted ? halo / zoom : 0;
    const QRectF visible((QRectF(rect()).topLeft() - paper.topLeft()) / zoom,
                         QRectF(rect()).size() / zoom);
    const auto viewport = paperPreview ? visible.intersected(QRectF(0, 0, 900, 640)) : visible;
    QRectF bounds = part.bounds;
    if(highlighted && !part.ink->controlGuides.isEmpty())
        for(const auto &line:part.ink->controlGuides) {
            const auto guide=QRectF(line.p1(),line.p2()).normalized().adjusted(-2/zoom,-2/zoom,2/zoom,2/zoom);
            bounds=bounds.united(guide);
        }
    if (part.infinite) {
        const auto margin = part.ink->pen.widthF() / 2 + pad + 2 / zoom;
        const auto line = part.ink->lineIn(viewport.adjusted(-margin, -margin, margin, margin));
        if (line.isNull())
            return {};
        bounds = QRectF(line.p1(), line.p2()).normalized().adjusted(-margin, -margin, margin, margin);
    }
    const auto clipped = bounds.adjusted(-pad, -pad, pad, pad).intersected(viewport);
    if (clipped.isEmpty())
        return {};
    const QRectF ink(paper.topLeft() + clipped.topLeft() * zoom, clipped.size() * zoom);
    return ink.toAlignedRect().adjusted(-2, -2, 2, 2);
}

void Canvas::Ink::draw(QPainter &painter, bool infinite, const QRectF &clip) const {
    if (infinite) {
        const auto pad = painter.pen().widthF() / 2 + 1.;
        const auto line = lineIn(clip.adjusted(-pad, -pad, pad, pad));
        if (!line.isNull())
            painter.drawLine(line);
    } else if (!geometryPath.isEmpty()) {
        painter.drawPath(geometryPath);
    } else if (!strokes.isEmpty()) {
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
    drawLabelPaths(painter, paths, origin, zoom);
}

void Canvas::Fragment::drawStyled(QPainter &painter, const QRectF &clip) const {
    if (strokeOpacity == 0. && (fillOpacity == 0. || ink->fill.style() == Qt::NoBrush))
        return;
    auto pen = ink->pen;
    auto fill = ink->fill;
    if (strokeOpacity == 0.) {
        pen.setStyle(Qt::NoPen);
    } else if (strokeOpacity != 1.) {
        auto color = pen.color();
        color.setAlphaF(color.alphaF() * strokeOpacity);
        pen.setColor(color);
    }
    if (fillOpacity == 0.) {
        fill.setStyle(Qt::NoBrush);
    } else if (fillOpacity != 1. && fill.style() != Qt::NoBrush) {
        auto color = fill.color();
        color.setAlphaF(color.alphaF() * fillOpacity);
        fill.setColor(color);
    }
    painter.setPen(pen);
    painter.setBrush(fill);
    ink->draw(painter, infinite, clip);
}

void Canvas::Fragment::paint(QPainter &painter, const QRectF &paper, const QRectF &clip, Highlight highlight, bool hovered) {
    const double zoom = paper.width() / 900;
    if (layer != 3) {
        // Keep the selection and construction rings visible over the hover wash.
        if (hovered) {
            if (layer == 2) {
                painter.setPen(Qt::NoPen);
                painter.setBrush(PaperChrome::withAlpha(PaperChrome::selection, 60));
                const auto radius = ink->radius + halo / zoom;
                painter.drawEllipse(ink->vertices.front(), radius, radius);
            } else {
                painter.setBrush(Qt::NoBrush);
                painter.setPen(QPen(PaperChrome::withAlpha(PaperChrome::selection, 33), ink->pen.widthF() + 6 / zoom,
                                    Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                ink->draw(painter, infinite, clip);
            }
        }
        if (highlight != Highlight::Off) {
            painter.setBrush(Qt::NoBrush);
            if (layer == 2) {
                const bool selected = highlight == Highlight::Selected;
                const auto ring = ink->radius + (selected ? 3.5 : 2.5) / zoom;
                painter.setPen(QPen(PaperChrome::withAlpha(PaperChrome::selection, selected ? 255 : 165), (selected ? 2 : 1.5) / zoom));
                painter.drawEllipse(ink->vertices.front(), ring, ring);
            } else {
                painter.setPen(QPen(PaperChrome::withAlpha(PaperChrome::selection, 48), ink->pen.widthF() + 8 / zoom,
                                    Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
                ink->draw(painter, infinite, clip);
            }
        }
        if (opacity != 1)
            painter.setOpacity(opacity);
        drawStyled(painter, clip);
        return;
    }
    const QPointF topLeft = paper.topLeft() + bounds.topLeft() * zoom;
    if (hovered || highlight == Highlight::Selected) {
        const QRectF outline(topLeft, bounds.size() * zoom);
        painter.setPen(highlight == Highlight::Selected ? PaperChrome::withAlpha(PaperChrome::selection, 180) : QColor(Qt::transparent));
        painter.setBrush(PaperChrome::withAlpha(PaperChrome::selection, hovered ? 30 : 12));
        painter.drawRoundedRect(outline.adjusted(-3, -3, 3, 3), 4, 4);
    }

    // A wide formula at high magnification can dwarf the viewport. Render it
    // directly into the clipped painter instead of allocating a giant pixmap.
    if (opacity != 1)
        painter.setOpacity(opacity);
    const double ratio = painter.device()->devicePixelRatioF();
    const auto size = (bounds.size() * zoom + QSizeF(4, 4)) * ratio;
    if (size.width() > 4096 || size.height() > 4096 || size.width() * size.height() > 1024 * 1024) {
        Profile::Span direct("qt_label_direct");
        ink->drawLabel(painter, paper.topLeft() + offset * zoom, zoom);
        return;
    }

    // Keep labels at the device resolution of this view. A move only changes
    // their origin. Resizing or moving between screens rerasterizes the paths.
    const QPointF pad(2, 2);
    auto &label = ink->label;
    if (ink->labelZoom != zoom || label.devicePixelRatioF() != ratio) {
        Profile::Span raster("qt_label_raster");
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
    return printPage(printer, QRectF(0, 0, 900, 640));
}

bool Canvas::printPage(QPrinter &printer, const QRectF &region, double width) const {
    if (!region.isValid())
        return false;
    QPainter painter;

    // The print device's origin is the printable area's top left. Never print
    // viewport transforms, selection handles or the screen-resolution label cache.
    const auto page = printer.pageRect(QPrinter::DevicePixel);
    const double maximumFit = std::min(page.width() / region.width(), page.height() / region.height());
    const double fit = width > 0 ? width / region.width() * printer.resolution() / 96. : maximumFit;
    if (!std::isfinite(fit) || fit <= 0. || fit > maximumFit + 1e-8 || !painter.begin(&printer))
        return false;
    painter.translate((page.width() - region.width() * fit) / 2, (page.height() - region.height() * fit) / 2);
    painter.scale(fit, fit);
    painter.translate(-region.topLeft());
    painter.setClipRect(region);
    painter.setRenderHint(QPainter::Antialiasing);
    for (const auto *part : paintOrder) {
        painter.setOpacity(part->opacity);
        if (part->layer == 3) {
            part->ink->drawLabel(painter, part->offset, 1.);
        } else {
            part->drawStyled(painter, region);
        }
    }
    return painter.end() && printer.printerState() != QPrinter::Error
           && printer.printerState() != QPrinter::Aborted;
}

void Canvas::paintEvent(QPaintEvent *event) {
    const Profile::Scope trace(paintTrace);
    Profile::Span elapsed("qt_paint", paintTrace);
    QPainter painter(this);
    const auto &dirty = event->region();
    painter.setClipRegion(dirty);
    const QRectF paper = sheet();
    if (paperPreview) {
        if (!paper.contains(dirty.boundingRect())) {
            painter.fillRect(rect(), desk);
            painter.fillRect(paper.adjusted(-1, 0, 1, 4), QColor(24, 35, 60, 8));
            painter.fillRect(paper.translated(0, 2), QColor(24, 35, 60, 12));
        }
        painter.fillRect(paper, PaperChrome::paper);
    } else {
        painter.fillRect(rect(), PaperChrome::paper);
    }

    {
        Profile::Span grid("qt_paint_grid", paintTrace);
        paintGrid(painter);
    }

    Profile::Span ink("qt_paint_ink", paintTrace);
    // Unchanged ink can still lie above or below a moved or deleted fragment.
    painter.save();
    if (paperPreview)
        painter.setClipRect(paper, Qt::IntersectClip);
    const auto clip = drawingClip();
    painter.setRenderHint(QPainter::Antialiasing);
    painter.translate(paper.topLeft());
    painter.scale(paper.width() / 900, paper.width() / 900);
    bool labels = false;
    for (auto *part : paintOrder) {
        const auto mark = highlight(*part);
        const bool hovered = part->id == hoverId;
        if (!dirty.intersects(inkRect(paper, *part, hovered || mark != Highlight::Off)))
            continue;
        if (part->layer == 3 && !labels) {
            painter.resetTransform();
            labels = true;
        }
        part->paint(painter, paper, clip, mark, hovered);
        if (part->opacity != 1)
            painter.setOpacity(1);
    }
    painter.resetTransform();
    painter.setPen(QPen(PaperChrome::selection,1.,Qt::DashLine));
    for(const auto *part:paintOrder) {
        if(!selectionIds.contains(part->id)) continue;
        for(const auto &guide:part->ink->controlGuides)
            painter.drawLine(toWidget(guide.p1()),toWidget(guide.p2()));
    }
    for (const auto *handle : handles()) {
        const auto box = handleRect(*handle);
        if (!box.intersects(rect()))
            continue;
        const bool hovered = hoverId == handle->id || hasPicked(handle->id);
        const auto color = handle->draggable() ? PaperChrome::selection : PaperChrome::derivedHandle;
        painter.setPen(QPen(color, hovered ? 2.5 : 1.5));
        painter.setBrush(hovered ? PaperChrome::hoverHandle : PaperChrome::paper);
        painter.drawRoundedRect(box, 3, 3);
    }
    painter.restore();
    ink.finish();
    Profile::Span overlay("qt_paint_overlay", paintTrace);
    if (paperPreview) {
        painter.setPen(Theme::colors().paperEdge);
        painter.drawRect(paper);
    }
    paintSnapOverlay(painter);
    drawPathDraft(painter);
    if (marquee) {
        const bool crossing = marqueeEnd.x() < origin.x();
        const auto color = crossing ? PaperChrome::crossing : PaperChrome::selection;
        painter.setPen(QPen(color, 1., crossing ? Qt::DashLine : Qt::SolidLine));
        painter.setBrush(QColor(color.red(), color.green(), color.blue(), 28));
        painter.drawRect(marqueeRect());
    }
}

void Canvas::drawPathDraft(QPainter &painter) const {
    if (pathPoints.isEmpty()) return;
    QList<QPointF> nodes;
    for (const auto &entry : pathPoints) {
        const auto node=entry.toObject();
        nodes.append(worldToWidget({node["x"].toDouble(),node["y"].toDouble()}));
    }
    if(pathHover) nodes.append(worldToWidget(*pathHover));
    painter.save();
    if(paperPreview) painter.setClipRect(sheet());
    const auto color=PaperChrome::selection;
    painter.setPen(QPen(color,1.25,Qt::DashLine));
    painter.setBrush(Qt::NoBrush);
    painter.drawPolyline(QPolygonF(nodes));
    QPainterPath preview;
    preview.moveTo(nodes.front());
    if(tool==Tool::QuadraticBezier && nodes.size()==3) preview.quadTo(nodes[1],nodes[2]);
    else if(tool==Tool::CubicBezier && nodes.size()==4) preview.cubicTo(nodes[1],nodes[2],nodes[3]);
    else if(tool==Tool::Polyline || tool==Tool::Polygon) {
        qsizetype i=1;
        auto add=[&](int arity){
            if(arity==1)preview.lineTo(nodes[i]);
            else if(arity==2)preview.quadTo(nodes[i],nodes[i+1]);
            else preview.cubicTo(nodes[i],nodes[i+1],nodes[i+2]);
            i+=arity;
        };
        for(int arity:pathVerbs) add(arity);
        if(nodes.size()-i==nextPathArity) add(nextPathArity);
        if(tool==Tool::Polygon && nodes.size()>2 && i==nodes.size()) preview.closeSubpath();
    }
    painter.setPen(QPen(color,2.,Qt::SolidLine,Qt::RoundCap,Qt::RoundJoin));
    painter.drawPath(preview);
    painter.setBrush(PaperChrome::paper);
    for(qsizetype i=0;i<pathPoints.size();++i) painter.drawEllipse(nodes[i],3.5,3.5);
    painter.restore();
}
