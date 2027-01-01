#pragma once

#include <QCursor>
#include <QGuiApplication>
#include <QList>
#include <QScreen>
#include <QSettings>
#include <QWidget>
#include <QWindow>

#include <algorithm>

namespace WindowPlacement {
inline qsizetype matchingScreen(const QRect &saved, const QList<QRect> &screens) {
    qsizetype best = -1;
    qint64 largestArea = 0;
    if (!saved.isValid())
        return best;
    for (qsizetype i = 0; i < screens.size(); ++i) {
        const auto overlap = saved.intersected(screens[i]);
        const auto area = overlap.isValid() ? qint64(overlap.width()) * overlap.height() : 0;
        if (area > largestArea) {
            largestArea = area;
            best = i;
        }
    }
    return best;
}

// All coordinates are device-independent pixels. Reserve the native window
// decorations, not just the widget's client area, inside the usable screen.
inline QRect geometry(const QRect &available, QMargins frame, QSize size,
                      const QRect &remembered = {}) {
    auto usable = available.marginsRemoved(frame);
    if (!usable.isValid()) {
        frame = {};
        usable = available;
    }
    size = size.boundedTo(usable.size()).expandedTo(QSize(1, 1));
    QRect result(QPoint(), size);
    if (remembered.isValid()) {
        result.moveTopLeft({
            std::clamp(remembered.left(), usable.left(), usable.right() - size.width() + 1),
            std::clamp(remembered.top(), usable.top(), usable.bottom() - size.height() + 1)});
    } else {
        result.moveCenter(usable.center());
        result.translate(available.center() - result.marginsAdded(frame).center());
    }
    return result;
}

inline void show(QWidget &window, QSettings &settings) {
    const auto saved = settings.value("workspace/windowGeometry").toRect();
    const auto maximized = settings.value("workspace/windowMaximized", false).toBool();
    const auto screens = QGuiApplication::screens();
    QList<QRect> areas;
    for (const auto *screen : screens)
        areas.append(screen->availableGeometry());
    const auto match = matchingScreen(saved, areas);
    auto *screen = match >= 0 ? screens[match] : QGuiApplication::screenAt(QCursor::pos());
    if (!screen)
        screen = QGuiApplication::primaryScreen();
    if (screen) {
        // Create the native window before requesting its decoration margins.
        // On compositors which don't permit positioning, the compositor owns
        // the final location (the requested size still applies).
        (void)window.winId();
        window.windowHandle()->setScreen(screen);
        const auto area = screen->availableGeometry();
        const auto frame = window.windowHandle()->frameMargins();
        const auto target = geometry(area, frame, saved.isValid() ? saved.size() : window.size(),
                                     match >= 0 ? saved : QRect());
        window.setGeometry(target);
    }
    if (maximized && saved.isValid())
        window.showMaximized();
    else
        window.show();
}

inline void save(const QWidget &window, QSettings &settings) {
    const auto normal = window.normalGeometry();
    if (normal.isValid()) {
        settings.setValue("workspace/windowGeometry", normal);
        settings.setValue("workspace/windowMaximized", window.isMaximized());
    }
}
}
