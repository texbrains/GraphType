#include "test_helpers.h"
#include "theme.h"
#include "profile.h"
#include "translations.h"

#include <QElapsedTimer>
#include <QFile>
#include <QJsonDocument>
#include <QPaintEvent>
#include <QPushButton>
#include <QTemporaryDir>

#include <algorithm>
#include <vector>
#include <cstdio>
#include <string_view>

namespace {
int samples = 100; // Adjustable stress run length; ordinary benchmark remains 100.
enum class Mode { Latency, Pipeline, Burst };

QPoint target(QPoint start, int i, bool complex) {
    if (complex) {
        // A bounded, deterministic two-dimensional path; do not accidentally
        // drive the four defining lines through a chosen global degeneracy.
        const int j = i + 5;
        return start + QPoint(10 + j % 20, -12 + 2 * (j / 20));
    }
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
    Profile::Key appliedKey;

    bool eventFilter(QObject *, QEvent *event) override {
        if (event->type() == QEvent::Paint) {
            ++events;
            if (lastPainted != applied && static_cast<QPaintEvent *>(event)->region().contains(position)) {
                lastPainted = applied;
                ++distinct;
                Profile::mark("benchmark_paint_match", appliedKey);
            }
        }
        return false;
    }
};

void measure(Studio &studio, Canvas *canvas, QPoint start, Mode mode, bool complex, int objects) {
    Profile::mark(mode == Mode::Latency ? "benchmark_latency_begin" :
                  mode == Mode::Pipeline ? "benchmark_pipeline_begin" : "benchmark_burst_begin", {}, objects);
    Profile::mark("benchmark_target_paint_protocol", {}, 1);
    PaintCounter paints;
    canvas->installEventFilter(&paints);
    std::vector<QPointF> positions(samples);
    int sent = 0, matched = 0;
    auto move = [&] { mouse(canvas, QEvent::MouseMove, target(start, sent, complex)); };
    QObject::connect(canvas, &Canvas::moved, &paints, [&](const QString &name, double x, double y, bool preview) {
        check(preview && name == "P0" && sent < samples, "Unexpected benchmark move");
        positions[sent++] = {x, y};
    });
    QObject::connect(&studio, &Studio::previewApplied, &paints, [&](double x, double y) {
        const auto end = positions.begin() + sent;
        const auto it = std::find(positions.begin() + matched, end, QPointF(x, y));
        check(it != end, "Unexpected or out-of-order preview");
        matched = int(it - positions.begin()) + 1;
        paints.position = target(start, matched - 1, complex);
        paints.appliedKey = Profile::current();
        Profile::mark("benchmark_preview_applied", paints.appliedKey);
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
        std::vector<double> times(samples), handlers(samples);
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
        auto median = [](const std::vector<double> &values) {
            return (values[(values.size() - 1) / 2] + values[values.size() / 2]) / 2;
        };
        auto percentile = [](const std::vector<double> &values, size_t percent) {
            return values[(values.size() * percent + 99) / 100 - 1];
        };
        std::printf(" (%d frames, ms) median %.2f  p95 %.2f  max %.2f  p99 %.2f\n",
                    samples, median(times), percentile(times, 95), times.back(), percentile(times, 99));
        std::printf("  serialized: %.2f ms total, %.1f painted/s, handler median %.4f ms\n",
                    total, 1000 * samples / total, median(handlers));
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
    Profile::mark(mode == Mode::Latency ? "benchmark_latency_end" :
                  mode == Mode::Pipeline ? "benchmark_pipeline_end" : "benchmark_burst_end", {}, objects);
}
}

int main(int argc, char **argv) {
    bool mixedOnly = false;
    int mixedBlocks = 64;
    QString trajectoryPath, imagePath;
    // Consume benchmark-specific flags before the application's language parser.
    for (int i = 1; i < argc;) {
        const std::string_view option(argv[i]);
        int consumed = 0;
        if (option == "--mixed-only") {
            mixedOnly = true;
            consumed = 1;
        } else if (option == "--blocks") {
            check(i + 1 < argc, "--blocks needs a nonnegative integer");
            bool ok = false;
            mixedBlocks = QString::fromUtf8(argv[i + 1]).toInt(&ok);
            check(ok && mixedBlocks >= 0 && mixedBlocks <= 371, "Invalid mixed block count");
            mixedOnly = true;
            consumed = 2;
        } else if (option == "--samples") {
            check(i + 1 < argc, "--samples needs an integer");
            bool ok = false;
            samples = QString::fromUtf8(argv[i + 1]).toInt(&ok);
            check(ok && samples >= 2 && samples <= 10000, "Invalid sample count");
            consumed = 2;
        } else if (option == "--trajectory-out" || option == "--image-out") {
            check(i + 1 < argc, "Output option needs a file path");
            (option == "--trajectory-out" ? trajectoryPath : imagePath) = QString::fromUtf8(argv[i + 1]);
            consumed = 2;
        }
        if (consumed) {
            for (int j = i; j <= argc - consumed; ++j) argv[j] = argv[j + consumed];
            argc -= consumed;
        } else {
            ++i;
        }
    }
    check((trajectoryPath.isEmpty() && imagePath.isEmpty()) || mixedOnly,
          "Output options require --mixed-only or --blocks");
    QApplication app(argc, argv);
    configureApplication(app);
    Theme::controller().setMode(Theme::Mode::Light, false); // stable benchmark chrome, no saved preference change
    Translations translations(app);
    for (int scenario = mixedOnly ? 3 : 0; scenario < 4; ++scenario) {
        const bool fanOut = scenario == 1;
        const bool complex = scenario >= 2;
        const bool mixed = scenario == 3;
        Studio studio;
        studio.setAttribute(Qt::WA_DontShowOnScreen, app.platformName() != "offscreen");
        studio.show();
        auto *editor = studio.findChild<QPlainTextEdit *>();
        auto *canvas = studio.findChild<Canvas *>();
        canvas->setSnapSettings({}); // Compare identical unsnapped drag paths regardless of user preferences.
        auto *undo = studio.findChild<QPushButton *>("undo");
        waitIdle(studio);
        QElapsedTimer load;
        load.start();
        QString source;
        QJsonObject command;
        QTemporaryDir mixedFixture;
        if (complex) {
            QString fileName = ":/examples/complete_quadrilateral.gtype";
            QFile file(fileName);
            check(file.open(QIODevice::ReadOnly), "Missing native benchmark drawing");
            auto doc = QJsonDocument::fromJson(file.readAll()).object();
            file.close();
            if (mixed) {
                // Same five-object blocks as scene.py; 64 yield 511 declarations.
                // Generate the persisted fixture through the engine so all
                // IDs, styles and framing remain valid.
                Session generator;
                check(request(generator, {{"op", "open"}, {"document", doc}})["ok"].toBool(), "Mixed fixture open failed");
                QStringList lines;
                QString previous = "P0";
                for (int i = 0; i < mixedBlocks; ++i) {
                    const auto p = QString("StressP%1").arg(i);
                    const auto c = QString("StressCircle%1").arg(i);
                    lines << QString("%1=midpoint(%2,X%3)").arg(p, previous).arg(i % 16)
                          << QString("%1=circle(%2,%3)").arg(c, p, QString("I%1").arg(i % 4) + "0")
                          << QString("StressEdge%1=segment(%2,V01)").arg(i).arg(p)
                          << QString("StressLabel%1=formula(%2,\"z_{%1}^2\")").arg(i).arg(p)
                          << QString("StressMeasure%1=measure(%2)").arg(i).arg(c);
                    previous = p;
                }
                if (mixedBlocks)
                    check(request(generator, {{"op", "append"}, {"source", lines.join('\n')}})["ok"].toBool(), "Mixed fixture append failed");
                doc = request(generator, {{"op", "inspect"}})["document"].toObject();
                check(doc["objects"].toObject().size() == 191 + 5 * mixedBlocks, "Wrong mixed fixture object count");
                check(mixedFixture.isValid(), "Cannot create temporary mixed drawing");
                fileName = mixedFixture.filePath("mixed.gtype");
                QFile output(fileName);
                check(output.open(QIODevice::WriteOnly), "Cannot write mixed drawing");
                check(output.write(QJsonDocument(doc).toJson()) > 0, "Mixed fixture write failed");
                output.close();
                load.restart();
            }
            source = doc["source"].toString();
            command = {{"op", "open"}, {"document", doc}};
            studio.openFile(fileName);
        } else {
            QStringList lines;
            for (int i = 0; i < (fanOut ? 256 : 512); ++i) {
                lines << QString("P%1=(%2,%3)").arg(i).arg(i % 20).arg(i / 20);
                if (fanOut && i)
                    lines << QString("s%1=segment(P0,P%1)").arg(i);
            }
            source = lines.join('\n');
            command = {{"op", "apply"}, {"source", source}};
            editor->setPlainText(source);
            ctrlEnter(editor);
        }
        waitIdle(studio);
        const double loadMs = double(load.nsecsElapsed()) / 1e6;
        check(canvas->isEnabled() && editor->toPlainText() == source, "Benchmark source failed");
        Session reference;
        const auto anchors = points(request(reference, command));
        check(anchors.contains("P0"), "Missing benchmark handle");
        const auto start = location(*canvas, anchors["P0"]);
        const int count = mixed ? 191 + mixedBlocks * 5 : complex ? 191 : fanOut ? 511 : 512;
        const auto description = mixed ? QString("%1-object mixed complete quadrilateral").arg(count)
            : complex ? QString("191-object complete quadrilateral")
            : fanOut ? QString("255 dependent segments") : QString("512 labeled points");
        std::printf("%s | open/apply to idle %.2f ms\n", qPrintable(description), loadMs);
        QString committed;
        for (Mode mode : {Mode::Latency, Mode::Pipeline, Mode::Burst}) {
            QJsonArray movements;
            QMetaObject::Connection capture;
            if (!trajectoryPath.isEmpty() && mode == Mode::Latency) {
                capture = QObject::connect(canvas, &Canvas::moved, &studio,
                    [&](const QString &name, double x, double y, bool preview) {
                        check(name == "P0", "Unexpected trajectory object");
                        movements.append(QJsonArray{x, y, preview});
                    });
            }
            mouse(canvas, QEvent::MouseButtonPress, start);
            QApplication::processEvents();
            for (int i = -5; i < 0; ++i) {
                mouse(canvas, QEvent::MouseMove, target(start, i, complex));
                waitIdle(studio);
            }
            measure(studio, canvas, start, mode, complex, count);
            mouse(canvas, QEvent::MouseButtonRelease, target(start, samples - 1, complex));
            waitIdle(studio);
            if (capture) {
                QObject::disconnect(capture);
                check(movements.size() == samples + 6, "Incomplete world trajectory");
                QFile output(trajectoryPath);
                check(output.open(QIODevice::WriteOnly | QIODevice::Truncate), "Cannot write world trajectory");
                const auto report = QJsonDocument(QJsonObject{{"blocks", mixedBlocks}, {"warmup", 5},
                    {"moves", movements}}).toJson(QJsonDocument::Compact);
                check(output.write(report) == report.size(), "Cannot save world trajectory");
            }
            if (mode == Mode::Latency) {
                committed = editor->toPlainText();
                // Correctness-only comparison after timing has stopped.
                if (!imagePath.isEmpty())
                    check(canvas->grab().save(imagePath), "Cannot save committed canvas comparison");
            }
            check(committed != source && editor->toPlainText() == committed, "Inconsistent drag commit");
            check(undo && undo->isEnabled(), "Cannot undo benchmark drag");
            undo->click();
            waitIdle(studio);
            check(editor->toPlainText() == source, "One undo did not restore benchmark source");
        }
    }
}
