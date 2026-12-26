#include "canvas.h"

#include <QApplication>
#include <QMouseEvent>
#include <QPainter>

Canvas::Canvas(QWidget *parent) : QWidget(parent) {
    setMouseTracking(true);
    setMinimumSize(350, 300);
}

bool Canvas::display(const QJsonObject &scene) {
    if (!image.load(scene["svg"].toString().toUtf8()))
        return false;
    points = scene["points"].toArray();
    scale = scene["scale"].toDouble();
    const auto focus = scene["center"].toArray();
    center = {focus.at(0).toDouble(), focus.at(1).toDouble()};
    first = {};
    update();
    return true;
}

QRectF Canvas::sheet() const {
    QSizeF size(900, 640);
    size.scale(width() - 40, height() - 40, Qt::KeepAspectRatio);
    QRectF paper({}, size);
    paper.moveCenter(QRectF(rect()).center());
    return paper;
}

void Canvas::paintEvent(QPaintEvent *) {
    QPainter painter(this);
    painter.fillRect(rect(), QColor("#edf1f5"));
    const QRectF paper = sheet();
    painter.fillRect(paper.translated(0, 3), QColor("#dfe5ec"));
    painter.fillRect(paper, Qt::white);
    if (image.isValid()) {
        painter.save();
        painter.setClipRect(paper);
        image.render(&painter, paper);
        painter.restore();
    }
    if (!first.isEmpty()) {
        painter.setRenderHint(QPainter::Antialiasing);
        painter.setPen(QPen(QColor("#16897e"), 2));
        painter.drawEllipse(toWidget({first["px"].toDouble(), first["py"].toDouble()}), 11, 11);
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
    for (auto entry : points) {
        auto point = entry.toObject();
        QPointF px(point["px"].toDouble(), point["py"].toDouble());
        auto location = toWidget(px);
        double distance = QLineF(position, location).length();
        if (distance <= radius) {
            radius = distance;
            nearest = point;
        }
    }
    return nearest;
}

void Canvas::setTool(Tool next) {
    tool = next;
    first = {};
    unsetCursor();
    update();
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
        update();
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
