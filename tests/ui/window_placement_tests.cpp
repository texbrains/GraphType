#include "test_helpers.h"
#include "window_placement.h"

#include <QTemporaryDir>

void checkWindowPlacement() {
    using namespace WindowPlacement;
    const QRect left(-1600, 0, 1600, 900);
    const QRect right(0, 40, 1920, 1040);
    const QList<QRect> monitors{left, right};
    const QMargins frame(8, 31, 8, 8);
    check(matchingScreen({}, monitors) == -1, "No saved geometry should choose the startup screen");
    check(matchingScreen(QRect(-1500, 25, 1200, 800), monitors) == 0,
          "Saved secondary monitor was not restored");
    check(matchingScreen(QRect(-100, 100, 800, 600), monitors) == 1,
          "Window crossing two monitors must prefer its largest overlap");
    check(matchingScreen(QRect(2000, 100, 800, 600), monitors) == -1,
          "Disconnected monitor must not swallow the window");

    auto client = geometry(right, frame, QSize(1200, 800));
    auto outer = client.marginsAdded(frame);
    check(outer.center() == right.center() && right.contains(outer),
          "First startup window is not centered within the available area");
    const QRect smaller(0, 40, 800, 520);
    client = geometry(smaller, frame, QSize(1200, 800));
    check(client.marginsAdded(frame) == smaller,
          "Window must shrink to fit a smaller screen excluding decorations");
    const QRect saved(-1300, 100, 1000, 640);
    check(geometry(left, frame, saved.size(), saved) == saved,
          "A valid previous location and size must be kept");
    const QRect out(-1850, -20, 2000, 1200);
    client = geometry(left, frame, out.size(), out);
    check(left.contains(client.marginsAdded(frame)),
          "Saved geometry must be clamped to changed screen bounds");

    // Exercise the startup/shutdown helpers with an actual widget, without
    // writing the user's real settings or launching a second editor.
    QTemporaryDir dir;
    check(dir.isValid(), "Cannot create temporary startup settings");
    QSettings settings(dir.filePath("settings.ini"), QSettings::IniFormat);
    QWidget first;
    first.resize(500, 350);
    first.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    show(first, settings);
    QApplication::processEvents();
    const auto remembered = first.normalGeometry();
    check(remembered.isValid(), "First startup invalid geometry");
    const auto screenArea = first.screen()->availableGeometry();
    const auto startupFrame = first.geometry().marginsAdded(first.windowHandle()->frameMargins());
    check((startupFrame.center() - screenArea.center()).manhattanLength() <= 2,
          "Actual first startup frame not centered");
    first.close();
    save(first, settings);

    QWidget second;
    second.resize(700, 500);
    second.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    show(second, settings);
    QApplication::processEvents();
    check(second.normalGeometry().size() == remembered.size(),
          "Startup settings did not restore client dimensions");
    check(screenArea.contains(second.frameGeometry()), "Restored frame escaped the available area");
    second.showMaximized();
    QApplication::processEvents();
    second.close();
    save(second, settings);
    check(settings.value("workspace/windowMaximized").toBool()
              && settings.value("workspace/windowGeometry").toRect().isValid(),
          "Maximizing did not preserve the normal geometry and state");

    QWidget third;
    third.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    show(third, settings);
    QApplication::processEvents();
    check(third.isMaximized(), "Saved maximized window did not reopen maximized");
    third.close();
}
