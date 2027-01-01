#pragma once

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainter>
#include <QPainterPath>
#include <utility>
#include <vector>

// The canvas and expression preview consume the same native filled paths.
// This boundary has no SVG parsing or intermediate raster format.
struct FilledLabelPath {
    QPainterPath path;
    QColor color;
};
using LabelPaths = std::vector<FilledLabelPath>;

inline bool readLabelPaths(const QJsonArray &entries, LabelPaths &paths) {
    using namespace Qt::StringLiterals;
    paths.reserve(entries.size());
    for (const auto entry : entries) {
        const auto object = entry.toObject();
        const auto commands = object["d"_L1].toArray();
        const auto color = QColor::fromString(object["fill"_L1].toString());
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

inline void drawLabelPaths(QPainter &painter, const LabelPaths &paths, QPointF origin, double zoom) {
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing);
    painter.translate(origin);
    painter.scale(zoom, zoom);
    for (const auto &[path, color] : paths)
        painter.fillPath(path, color);
    painter.restore();
}
