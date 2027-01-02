#include "icons.h"
#include "theme.h"

#include <QPainter>
#include <QIconEngine>
#include <QPixmapCache>
#include <QSvgRenderer>

namespace {
const char *pathFor(Icons::Shape shape) {
    using namespace Icons;
    switch (shape) {
    case Select: return "M4 3 20 12 13 13.5 9 21Z";
    case Arrow: return "M4 20 20 4M8.5 4H20v11.5";
    case Text: return "M4 8V5h16v3M12 5v14M8 19h8";
    case Axis: return "M4 4v16h17M4 9h3m-3 5h3m3 6v-3m5 3v-3M3 5l1-2 1 2m14 14 2 1-2 1";
    case Legend: return "M3 7h5m4 0h9M3 12h5m4 0h7M3 17h5m4 0h9";
    case Measure: return "M3 6v12M21 6v12M3 12h18M7 8l-4 4 4 4M17 8l4 4-4 4";
    case Formula: return "M3 9h9M3 21c6 0 3-18 10-18l2 1M12 12l7 8m-7 0 8-8";
    case Point: return "M12 3v3m0 12v3M3 12h3m12 0h3M9.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0";
    case Segment: return "M6.5 17.5l11-11M3 19a2 2 0 1 0 4 0 2 2 0 1 0-4 0M17 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
    case Polyline: return "M3 19 9 5 15 15 21 7M2 18h2v2H2ZM8 4h2v2H8ZM14 14h2v2h-2ZM20 6h2v2h-2Z";
    case Polygon: return "M3 18 7 4 20 7 21 19 3 18ZM2 17h2v2H2ZM6 3h2v2H6ZM19 6h2v2h-2ZM20 18h2v2h-2Z";
    case Bezier: return "M3 18C4 1 20 23 21 6M3 18 4 4M21 6 20 20M2 17h2v2H2ZM3 3h2v2H3ZM19 19h2v2h-2ZM20 5h2v2h-2Z";
    case Midpoint: return "M5 12h4.5m5 0H19M2 12a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M19 12a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M9.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0";
    case Circle: return "M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0M12 12l.4-.4m2.1-2.1 1-1M18 6l.1-.1";
    case Line: return "M3 21 21 3M6 16a2 2 0 1 0 4 0 2 2 0 1 0-4 0M14 8a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
    case Intersect: return "M3 19l7-5.5m4-3L21 5M6 3l4.5 7m3 4L18 21M9.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0";
    case Foot: return "M3 18h7m4 0h7M12 7v2m0 3v4M10 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0M10 18a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
    case Parallel: return "M3 16 16 3M8 21 21 8";
    case Perpendicular: return "M3 18h18M10 21V3m0 10h5v5";
    case Bisector: return "M4 3v17h17M4 20 20 4M4 10a10 10 0 0 1 10 10";
    case Tangent: return "M3 17 17 3M8 15a7 7 0 1 0 14 0 7 7 0 1 0-14 0M8 10a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
    case Angle: return "M16 4 3 19h18M10 11a10.6 10.6 0 0 1 3.6 8";
    case RightAngle: return "M5 3v16h16M5 12h7v7";
    case Ticks: return "M3 12h18M11 7l-3 10m8-10-3 10";
    case ParallelMark: return "M3 12h18M8 7l4 5-4 5m5-10 4 5-4 5";
    case Undo: return "M8 4 3 9l5 5M4 9h10a5.5 5.5 0 0 1 0 11h-4";
    case Redo: return "M16 4l5 5-5 5M20 9H10a5.5 5.5 0 0 0 0 11h4";
    case Grid: return "M4 4h16v16H4ZM4 9h16M4 15h16M9 4v16M15 4v16";
    case Paper: return "M6 3h8l4 4v14H6ZM14 3v5h4";
    case Appearance: return "M12 3v2m0 14v2M3 12h2m14 0h2M5.6 5.6l1.4 1.4m10 10 1.4 1.4M5.6 18.4l1.4-1.4m10-10 1.4-1.4M12 7a5 5 0 1 0 0 10 5 5 0 1 0 0-10Z";
    case Language: return "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M3 12h18M12 3c-5 4-5 14 0 18 5-4 5-14 0-18Z";
    case Panel: return "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM14 4v16";
    case Export: return "M12 15V3M7 8l5-5 5 5M4 14v5q0 1.5 1.5 1.5h13Q20 20.5 20 19v-5";
    case Fit: return "M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5M8 9h8v6H8Z";
    case Rename: return "M4 20l1-5L16.5 3.5q1-1 2 0l2 2q1 1 0 2L9 19ZM14 6l4 4";
    case Code: return "M7 6 1.5 12 7 18m10-12 5.5 6-5.5 6M14 4l-4 16";
    case Objects: return "M12 3 2 8l10 5 10-5ZM2 12l10 5 10-5M2 16l10 5 10-5";
    case CustomColor: return "M12 6v12M6 12h12";
    case Visible: return "M2 12Q12 -3 22 12Q12 27 2 12ZM9 12a3 3 0 1 0 6 0 3 3 0 1 0-6 0";
    case Hidden: return "M3 3l18 18M9 5q7-2 13 7l-3 3.6M5.2 8.2 2 12q6 9 14 6M9 10a3.5 3.5 0 0 0 5 5";
    case Lock: return "M7 10V7a5 5 0 0 1 10 0v3M6 10h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2ZM12 14v3";
    case Unlock: return "M7 10V7a5 5 0 0 1 9.6-2M6 10h12a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2v-7a2 2 0 0 1 2-2ZM12 14v3";
    }
    Q_UNREACHABLE();
}

QPixmap render(const char *path, const QColor &color) {
    const auto data = QByteArray(R"(<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><path fill="none" stroke=")")
        + color.name().toLatin1() + R"(" stroke-linecap="round" stroke-linejoin="round" stroke-width="1.8" d=")"
        + path + R"("/></svg>)";
    QPixmap image(64, 64);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    QSvgRenderer(data).render(&painter);
    return image;
}
}

namespace {
class ThemedEngine final : public QIconEngine {
public:
    using Render = std::function<QPixmap(QIcon::Mode, QIcon::State)>;
    ThemedEngine(QString id, Render render) : id(std::move(id)), render(std::move(render)) {}
    QIconEngine *clone() const override { return new ThemedEngine(id, render); }
    bool isNull() override { return false; }
    QString key() const override { return "GraphTypeThemeIcon"; }
    QPixmap pixmap(const QSize &size, QIcon::Mode mode, QIcon::State state) override {
        const auto cache = QString("GraphType:%1:%2:%3:%4:%5x%6").arg(id, Theme::colors().icon.name())
            .arg(int(mode)).arg(int(state)).arg(size.width()).arg(size.height());
        QPixmap image;
        if (!QPixmapCache::find(cache, &image)) {
            image = render(mode, state).scaled(size, Qt::KeepAspectRatio, Qt::SmoothTransformation);
            QPixmapCache::insert(cache, image);
        }
        return image;
    }
    QPixmap scaledPixmap(const QSize &size, QIcon::Mode mode, QIcon::State state, qreal scale) override {
        // Qt 6.8+ passes the device-independent requested size.
        auto result = pixmap(size * scale, mode, state);
        result.setDevicePixelRatio(scale);
        return result;
    }
    void paint(QPainter *painter, const QRect &rect, QIcon::Mode mode, QIcon::State state) override {
        const auto scale = painter->device()->devicePixelRatioF();
        const auto image = scaledPixmap(rect.size(), mode, state, scale);
        auto target = QRect(QPoint(), image.deviceIndependentSize().toSize());
        target.moveCenter(rect.center());
        painter->drawPixmap(target, image);
    }
private:
    QString id;
    Render render;
};
}

QIcon Icons::themed(const QString &id, std::function<QPixmap(QIcon::Mode, QIcon::State)> render) {
    return QIcon(new ThemedEngine(id, std::move(render)));
}

QIcon Icons::get(Shape shape) {
    return themed(QString("shape:%1").arg(int(shape)), [shape](QIcon::Mode mode, QIcon::State state) {
        const auto &c = Theme::colors();
        const bool on = shape == Export || (((shape >= Select && shape <= ParallelMark) || shape == Grid || shape == Paper) && state == QIcon::On);
        const auto color = mode == QIcon::Disabled ? c.disabled : on ? c.onPrimary : c.icon;
        return render(pathFor(shape), color);
    });
}

QIcon Icons::object(const QString &kind, const QColor &color) {
    // A small contrasting plate keeps actual black/white ink visible without recoloring it.
    auto icon = [color](const QPixmap &image) {
        QPixmap display = image;
        if (Theme::controller().dark() && color.lightness() < 110) {
            display.fill(Qt::transparent);
            QPainter p(&display);
            p.setRenderHint(QPainter::Antialiasing);
            p.setPen(Qt::NoPen);
            p.setBrush(QColor("#b6c1d0"));
            p.drawRoundedRect(display.rect().adjusted(1, 1, -1, -1), 9, 9);
            p.drawPixmap(0, 0, image);
        } else if (!Theme::controller().dark() && color.lightness() > 222) {
            display.fill(Qt::transparent);
            QPainter p(&display);
            p.setRenderHint(QPainter::Antialiasing);
            p.setPen(Qt::NoPen);
            p.setBrush(QColor("#4b5569"));
            p.drawRoundedRect(display.rect().adjusted(1, 1, -1, -1), 9, 9);
            p.drawPixmap(0, 0, image);
        }
        QIcon result(display);
        result.addPixmap(display, QIcon::Selected);
        return result;
    };
    static constexpr std::pair<QStringView, Shape> shapes[] = {
        {u"pointon",Point},{u"curveintersect",Point},{u"levelintersect",Point},{u"tangentat",Line},{u"leveltangent",Line},{u"trim",Bezier},{u"locus",Bezier},{u"segment", Segment}, {u"path", Bezier}, {u"closedpath", Polygon}, {u"region", Polygon}, {u"arrow", Arrow}, {u"formula", Formula}, {u"text", Text},
        {u"axis", Axis}, {u"legend", Legend}, {u"measure", Measure},
        {u"scalar", Formula}, {u"geometryvalue", Formula}, {u"function", Formula}, {u"expressionpoint", Point}, {u"coords", Axis}, {u"plot", Line},
        {u"slider", Formula}, {u"parametric", Line}, {u"polar", Line}, {u"conic", Circle}, {u"implicit", Line}, {u"curvelabel", Formula},
        {u"line", Line}, {u"intersect", Intersect}, {u"foot", Foot}, {u"parallel", Parallel},
        {u"perpendicular", Perpendicular}, {u"bisector", Bisector}, {u"linebisector", Bisector}, {u"tangent", Tangent},
        {u"angle", Angle}, {u"rightangle", RightAngle}, {u"ticks", Ticks}, {u"parallelmark", ParallelMark}
    };
    for (const auto &[name, shape] : shapes)
        if (kind == name)
            return icon(render(pathFor(shape), color));
    if (kind == "triangle")
        return icon(render("M12 3 22 20H2Z", color));
    const bool point = kind == "point" || kind == "midpoint" || kind == "center";
    QPixmap image(48, 48);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    p.setPen(QPen(color, 4));
    if (point)
        p.setBrush(color);
    const int r = point ? 8 : 16;
    p.drawEllipse(QPoint(24, 24), r, r);
    return icon(image);
}

QIcon Icons::swatch(const QColor &color, bool current) {
    QPixmap image(56, 56);
    image.fill(Qt::transparent);
    QPainter p(&image);
    p.setRenderHint(QPainter::Antialiasing);
    const QPoint center(28, 28);
    p.setPen(QPen(Theme::colors().accent, 3));
    if (current)
        p.drawEllipse(center, 25, 25);
    p.setPen(QPen(Theme::colors().border, 2));
    p.setBrush(color);
    p.drawEllipse(center, 17, 17);
    if (current) {
        p.setPen(QPen(color.lightness() < 165 ? Qt::white : Qt::black, 4, Qt::SolidLine, Qt::RoundCap));
        p.drawLine(20, 28, 26, 34);
        p.drawLine(26, 34, 37, 23);
    }
    return QIcon(image);
}
