#include "icons.h"

#include <QPainter>
#include <QSvgRenderer>

namespace {
const char *pathFor(Icons::Shape shape) {
    using namespace Icons;
    switch (shape) {
    case Select: return "M4 3 20 12 13 13.5 9 21Z";
    case Arrow: return "M4 20 20 4M8.5 4H20v11.5";
    case Formula: return "M3 9h9M3 21c6 0 3-18 10-18l2 1M12 12l7 8m-7 0 8-8";
    case Point: return "M12 3v3m0 12v3M3 12h3m12 0h3M9.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0";
    case Segment: return "M6.5 17.5l11-11M3 19a2 2 0 1 0 4 0 2 2 0 1 0-4 0M17 5a2 2 0 1 0 4 0 2 2 0 1 0-4 0";
    case Midpoint: return "M5 12h4.5m5 0H19M2 12a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M19 12a1.5 1.5 0 1 0 3 0 1.5 1.5 0 1 0-3 0M9.5 12a2.5 2.5 0 1 0 5 0 2.5 2.5 0 1 0-5 0";
    case Circle: return "M3.5 12a8.5 8.5 0 1 0 17 0 8.5 8.5 0 1 0-17 0M12 12l.4-.4m2.1-2.1 1-1M18 6l.1-.1";
    case Undo: return "M8 4 3 9l5 5M4 9h10a5.5 5.5 0 0 1 0 11h-4";
    case Redo: return "M16 4l5 5-5 5M20 9H10a5.5 5.5 0 0 0 0 11h4";
    case Language: return "M3 12a9 9 0 1 0 18 0 9 9 0 1 0-18 0M3 12h18M12 3c-5 4-5 14 0 18 5-4 5-14 0-18Z";
    case Panel: return "M5 4h14q2 0 2 2v12q0 2-2 2H5q-2 0-2-2V6q0-2 2-2ZM14 4v16";
    case Export: return "M12 15V3M7 8l5-5 5 5M4 14v5q0 1.5 1.5 1.5h13Q20 20.5 20 19v-5";
    case Fit: return "M4 9V4h5m6 0h5v5m0 6v5h-5m-6 0H4v-5M8 9h8v6H8Z";
    case Rename: return "M4 20l1-5L16.5 3.5q1-1 2 0l2 2q1 1 0 2L9 19ZM14 6l4 4";
    case Code: return "M7 6 1.5 12 7 18m10-12 5.5 6-5.5 6M14 4l-4 16";
    case Objects: return "M12 3 2 8l10 5 10-5ZM2 12l10 5 10-5M2 16l10 5 10-5";
    case CustomColor: return "M12 6v12M6 12h12";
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

QIcon Icons::get(Shape shape) {
    const auto path = pathFor(shape);
    QIcon icon(render(path, shape == Export ? Qt::white : QColor("#414756")));
    if (shape == Select || shape == Point || shape == Segment || shape == Midpoint || shape == Circle
        || shape == Arrow || shape == Formula)
        icon.addPixmap(render(path, Qt::white), QIcon::Normal, QIcon::On);
    return icon;
}

QIcon Icons::object(const QString &kind, const QColor &color) {
    // The selected row must still show the object's actual stroke color.
    auto icon = [](const QPixmap &image) {
        QIcon result(image);
        result.addPixmap(image, QIcon::Selected);
        return result;
    };
    if (kind == "segment")
        return icon(render(pathFor(Segment), color));
    if (kind == "arrow")
        return icon(render(pathFor(Arrow), color));
    if (kind == "formula")
        return icon(render(pathFor(Formula), color));
    if (kind == "triangle")
        return icon(render("M12 3 22 20H2Z", color));
    const bool point = kind == "point" || kind == "midpoint";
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
    p.setPen(QPen(color, 3));
    if (current)
        p.drawEllipse(center, 25, 25);
    p.setBrush(color);
    p.drawEllipse(center, 17, 17);
    if (current) {
        p.setPen(QPen(color.lightness() < 165 ? Qt::white : Qt::black, 4, Qt::SolidLine, Qt::RoundCap));
        p.drawLine(20, 28, 26, 34);
        p.drawLine(26, 34, 37, 23);
    }
    return QIcon(image);
}
