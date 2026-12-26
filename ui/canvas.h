#pragma once

#include <QJsonObject>
#include <QPen>
#include <QPixmap>
#include <QPolygonF>
#include <QSvgRenderer>
#include <QWidget>

#include <memory>
#include <unordered_map>
#include <vector>

class Canvas final : public QWidget {
    Q_OBJECT
public:
    enum class Tool { Select, Point, Segment, Midpoint, Circle };
    explicit Canvas(QWidget *parent);
    void setTool(Tool next);
    QString instruction() const;
    QPointF toWidget(QPointF px) const;
    bool display(const QJsonObject &scene);

signals:
    void toolChanged();
    void add(const QString &prefix, const QString &expression);
    void selected(const QString &name);
    void moved(const QString &name, double x, double y, bool preview);

private:
    void paintEvent(QPaintEvent *) override;
    void mousePressEvent(QMouseEvent *) override;
    void mouseMoveEvent(QMouseEvent *) override;
    void mouseReleaseEvent(QMouseEvent *) override;

    QRectF sheet() const;
    QRect markerBounds() const;
    QJsonObject hit(QPointF position) const;
    void sendMove(QPointF position, bool preview);
    void construct(const QJsonObject &point);

    struct Ink {
        QPen pen;
        QBrush fill;
        QPolygonF vertices;
        double radius = 0;
        std::unique_ptr<QSvgRenderer> renderer;
        QPixmap label;
        double labelZoom = 0;

        bool readGeometry(const QJsonObject &body, int layer);
    };

    struct Fragment {
        int layer;
        qint64 order;
        QRectF bounds;
        QPointF offset;
        QJsonObject point;
        std::unique_ptr<Ink> ink;

        bool read(const QJsonObject &item);
        void paint(QPainter &painter, const QRectF &paper);
    };

    qint64 serial = -1;
    std::unordered_map<qint64, Fragment> fragments;
    std::vector<Fragment *> paintOrder;
    Tool tool = Tool::Select;
    QJsonObject first;
    QPointF center;
    double scale = 0;
    QJsonObject anchor;
    QPointF origin;
    double pixelsPerUnit = 0;
    bool dragging = false;
};
