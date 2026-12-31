#pragma once

#include <QJsonObject>
#include <QList>
#include <QPainterPath>
#include <QPen>
#include <QPixmap>
#include <QPolygonF>
#include <QWidget>

#include <memory>
#include <unordered_map>
#include <vector>

class QPrinter;

class Canvas final : public QWidget {
    Q_OBJECT
public:
    enum class Tool {
        Select, Point, Segment, Midpoint, Circle, Arrow, Formula, Text,
        Line, Intersect, Foot, Parallel, Perpendicular, Bisector, Tangent,
        Angle, RightAngle, Ticks, ParallelMark
    };
    explicit Canvas(QWidget *parent);
    void setTool(Tool next);
    void setSelection(qint64 id, const QList<qint64> &inputs);
    void setHover(qint64 id);
    QString instruction() const;
    QPointF toWidget(QPointF px) const;
    bool display(const QJsonObject &scene);
    bool canLabel(qint64 id) const;
    bool printPage(QPrinter &printer) const;
    void resetView();
    void zoomBy(double factor);

signals:
    void toolChanged();
    void add(const QString &prefix, const QString &expression);
    void selected(qint64 id);
    void hoverChanged(qint64 id);
    void contextRequested(qint64 id, QPoint globalPosition);
    void moved(const QString &name, double x, double y, bool preview);
    void labelMoved(const QString &name, double dx, double dy, bool preview);
    void annotationRequested(qint64 id, bool formula);
    void zoomChanged(double zoom);

private:
    bool event(QEvent *) override;
    void paintEvent(QPaintEvent *) override;
    void wheelEvent(QWheelEvent *) override;
    void keyPressEvent(QKeyEvent *) override;
    void keyReleaseEvent(QKeyEvent *) override;
    void mousePressEvent(QMouseEvent *) override;
    void mouseMoveEvent(QMouseEvent *) override;
    void mouseReleaseEvent(QMouseEvent *) override;
    void leaveEvent(QEvent *) override;
    void contextMenuEvent(QContextMenuEvent *) override;

    QRectF sheet() const;
    static QRect inkRect(const QRectF &paper, const QRectF &bounds, bool highlighted);
    void zoomAt(QPointF position, double factor);
    void sendMove(QPointF position, bool preview);

    struct Ink {
        struct FilledPath {
            QPainterPath path;
            QColor color;
        };

        QPen pen;
        QBrush fill;
        QPolygonF vertices;
        QList<QPolygonF> strokes;
        QPolygonF tail;
        bool openHead = false;
        double radius = 0;
        std::vector<FilledPath> paths;
        QPixmap label;
        double labelZoom = 0;

        bool readGeometry(const QJsonObject &body, int layer);
        bool readLabel(const QJsonArray &paths);
        void drawLabel(QPainter &painter, QPointF origin, double zoom) const;
        void draw(QPainter &painter) const;
        double outlineDistance(QPointF p) const;
    };

    enum class Highlight { Off, Selected, Input };

    struct Fragment {
        qint64 key = 0;
        qint64 id = 0;
        int layer = 0;
        qint64 order = 0;
        bool locked = false;
        QString name;
        QString kind;
        double opacity = 1;
        QRectF bounds;
        QPointF offset;
        QJsonObject point;
        QString labelName;
        QPointF labelAnchor;
        std::unique_ptr<Ink> ink;

        bool read(const QJsonObject &item);
        bool draggable() const { return !locked && ((layer == 3 && kind != "axis") || point["free"].toBool()); }
        void paint(QPainter &painter, const QRectF &paper, Highlight highlight, bool hovered);
    };

    struct Pick {
        qint64 id;
        QString name;
    };
    bool hasPicked(qint64 id) const;
    bool accepts(const Fragment &part, Tool mode) const;
    const Fragment *hit(QPointF position, Tool mode) const;
    void construct(const Fragment &part, Qt::KeyboardModifiers modifiers);
    Highlight highlight(const Fragment &part) const;
    QRegion selectionBounds() const;
    QList<const Fragment *> handles() const;
    QRectF handleRect(const Fragment &handle) const;
    QRegion handleBounds() const;

    QBrush desk;
    qint64 serial = -1;
    std::unordered_map<qint64, Fragment> fragments;
    std::unordered_map<qint64, Fragment> hiddenPoints;
    std::vector<Fragment *> paintOrder;
    Tool tool = Tool::Select;
    qint64 selectedId = 0;
    qint64 hoverId = 0;
    QList<qint64> inputIds;
    QList<Pick> picks;
    QPointF center;
    double scale = 0;
    double viewZoom = 1;
    QPointF viewShift;
    bool spaceHeld = false;
    Qt::MouseButton panButton = Qt::NoButton;
    QPointF panStart;
    QString dragName;
    QPointF dragStart;
    bool dragLabel = false;
    QPointF origin;
    double pixelsPerUnit = 0;
    bool dragging = false;
};
