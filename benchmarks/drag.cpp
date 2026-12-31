#include "test_helpers.h"
#include "theme.h"
#include "translations.h"

#include <QElapsedTimer>
#include <QPaintEvent>
#include <QPushButton>

#include <algorithm>
#include <array>
#include <cstdio>

namespace {
constexpr int samples = 100;
enum class Mode { Latency, Pipeline, Burst };

QPoint target(QPoint start, int i) {
    return start + QPoint(24 + 2 * i, -16 - i);
}

// Qt can merge multiple updates into one paint, or repaint the same preview twice.
class PaintCounter final : public QObject {
public:
    QPoint position;
    int applied = 0;
    int lastPainted = 0;
    int distinct = 0;
    int events = 0;

    bool eventFilter(QObject *, QEvent *event) override {
        if (event->type() == QEvent::Paint) {
            ++events;
            if (lastPainted != applied && static_cast<QPaintEvent *>(event)->region().contains(position)) {
                lastPainted = applied;
                ++distinct;
            }
        }
        return false;
    }
};

void measure(Studio &studio, Canvas *canvas, QPoint start, Mode mode) {
    PaintCounter paints;
    canvas->installEventFilter(&paints);
    std::array<QPointF, samples> positions;
    int sent = 0, matched = 0;
    auto move = [&] { mouse(canvas, QEvent::MouseMove, target(start, sent)); };
    QObject::connect(canvas, &Canvas::moved, &paints, [&](const QString &name, double x, double y, bool preview) {
        check(preview && name == "P0" && sent < samples, "Unexpected benchmark move");
        positions[sent++] = {x, y};
    });
    QObject::connect(&studio, &Studio::previewApplied, &paints, [&](double x, double y) {
        const auto end = positions.begin() + sent;
        const auto it = std::find(positions.begin() + matched, end, QPointF(x, y));
        check(it != end, "Unexpected or out-of-order preview");
        matched = int(it - positions.begin()) + 1;
        paints.position = target(start, matched - 1);
        ++paints.applied;
        // Issue the next request before Qt paints the current response.
        if (mode == Mode::Pipeline && sent < samples)
            move();
    });
    auto finish = [&] {
        // The event filter runs before paintEvent. Check completion after dispatch returns.
        waitFor([&] { return studio.idle() && paints.lastPainted == paints.applied; },
                "Missing benchmark paint");
        check(matched == sent, "Last preview did not match the last input");
    };

    QElapsedTimer timer;
    if (mode == Mode::Latency) {
        std::array<double, samples> times, handlers;
        double total = 0;
        for (int i = 0; i < samples; ++i) {
            timer.start();
            move();
            handlers[i] = double(timer.nsecsElapsed()) / 1e6;
            finish();
            times[i] = double(timer.nsecsElapsed()) / 1e6;
            total += times[i];
        }
        check(paints.distinct == samples, "Missing individually painted preview");
        std::sort(times.begin(), times.end());
        std::sort(handlers.begin(), handlers.end());
        std::printf(" (100 frames, ms) median %.2f  p95 %.2f  max %.2f\n",
                    (times[49] + times[50]) / 2, times[94], times.back());
        std::printf("  serialized: %.2f ms total, %.1f painted/s, handler median %.4f ms\n",
                    total, 1000 * samples / total, (handlers[49] + handlers[50]) / 2);
    } else {
        timer.start();
        move();
        if (mode == Mode::Burst) {
            for (int i = 1; i < samples; ++i)
                move();
        }
        finish();
        const double ms = double(timer.nsecsElapsed()) / 1e6;
        check(sent == samples, "Missing benchmark input");
        if (mode == Mode::Pipeline) {
            check(paints.applied == samples, "Pipeline skipped a preview");
            std::printf("  pipeline: %d applied, %d painted, %d paint events, %.2f ms total, "
                        "%.2f ms/preview, %.1f applied/s, %.1f painted/s\n",
                        paints.applied, paints.distinct, paints.events, ms, ms / samples,
                        1000 * paints.applied / ms, 1000 * paints.distinct / ms);
        } else {
            check(paints.applied == 2, "Expected only the first and latest burst positions");
            std::printf("  burst: %d moves, %d applied, %d painted, %d paint events, %.2f ms to last paint\n",
                        sent, paints.applied, paints.distinct, paints.events, ms);
        }
    }
    canvas->removeEventFilter(&paints);
}
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    configureApplication(app);
    Translations translations(app);
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, app.platformName() != "offscreen");
    studio.show();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *undo = studio.findChild<QPushButton *>("undo");
    waitIdle(studio);
    for (bool fanOut : {false, true}) {
        QStringList lines;
        for (int i = 0; i < (fanOut ? 256 : 512); ++i) {
            lines << QString("P%1=(%2,%3)").arg(i).arg(i % 20).arg(i / 20);
            if (fanOut && i)
                lines << QString("s%1=segment(P0,P%1)").arg(i);
        }
        const auto source = lines.join('\n');
        editor->setPlainText(source);
        ctrlEnter(editor);
        waitIdle(studio);
        check(canvas->isEnabled(), "Benchmark source failed");
        Session reference;
        const auto anchors = points(request(reference, {{"op", "apply"}, {"source", source}}));
        check(anchors.contains("P0"), "Missing benchmark handle");
        const auto start = location(*canvas, anchors["P0"]);
        std::printf("%s", fanOut ? "255 dependent segments" : "512 labeled points");
        QString committed;
        for (Mode mode : {Mode::Latency, Mode::Pipeline, Mode::Burst}) {
            mouse(canvas, QEvent::MouseButtonPress, start);
            QApplication::processEvents();
            for (int i = -5; i < 0; ++i) {
                mouse(canvas, QEvent::MouseMove, target(start, i));
                waitIdle(studio);
            }
            measure(studio, canvas, start, mode);
            mouse(canvas, QEvent::MouseButtonRelease, target(start, samples - 1));
            waitIdle(studio);
            if (mode == Mode::Latency)
                committed = editor->toPlainText();
            check(committed != source && editor->toPlainText() == committed, "Inconsistent drag commit");
            check(undo && undo->isEnabled(), "Cannot undo benchmark drag");
            undo->click();
            waitIdle(studio);
            check(editor->toPlainText() == source, "One undo did not restore benchmark source");
        }
    }
}
