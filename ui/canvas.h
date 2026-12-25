#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QSvgRenderer>
#include <QWidget>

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
    QJsonObject hit(QPointF position) const;
    void sendMove(QPointF position, bool preview);
    void construct(const QJsonObject &point);

    QSvgRenderer image;
    QJsonArray points;
    Tool tool = Tool::Select;
    QJsonObject first;
    QPointF center;
    double scale = 0;
    QJsonObject anchor;
    QPointF origin;
    double pixelsPerUnit = 0;
    bool dragging = false;
};
