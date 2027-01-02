#pragma once

#include <QColor>

// Screen-only editor guides on the actual white drawing surface. Neither the
// application appearance nor these colors are inputs to the drawing/export model.
namespace PaperChrome {
inline const QColor paper(Qt::white);
inline const QColor selection("#3265ed");
inline const QColor derivedHandle("#747c90");
inline const QColor hoverHandle("#dbe7ff");
inline const QColor crossing("#237a53");
inline const QColor guide("#17815c");
inline const QColor gridOrigin("#b7c3d6");
inline const QColor gridMajor("#dfe5ee");
inline const QColor gridMinor("#edf0f4");
inline QColor withAlpha(QColor color, int alpha) {
    color.setAlpha(alpha);
    return color;
}
}
