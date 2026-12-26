// Runs against the real sibling engine. Usage: GraphTypeSmoke [screenshot.png] [--language locale].
#include "canvas.h"
#include "studio.h"
#include "theme.h"
#include "translations.h"

#include <QElapsedTimer>
#include <QFile>
#include <QHash>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLabel>
#include <QLocale>
#include <QPaintEvent>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTreeWidget>

#include <algorithm>
#include <array>
#include <cstdio>

namespace {
void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}

QHash<QString, QJsonObject> points(const QJsonObject &frame) {
    QHash<QString, QJsonObject> result;
    for (const auto value : frame["upsert"].toArray()) {
        const auto part = value.toObject();
        if (part["layer"].toInt() == 2) {
            const auto point = part["point"].toObject();
            result.insert(point["name"].toString(), point);
        }
    }
    return result;
}

QPoint location(const Canvas &canvas, const QJsonObject &point) {
    return canvas.toWidget({point["px"].toDouble(), point["py"].toDouble()}).toPoint();
}

class PaintRecorder final : public QObject {
public:
    QRegion region;

    bool eventFilter(QObject *, QEvent *event) override {
        if (event->type() == QEvent::Paint)
            region += static_cast<QPaintEvent *>(event)->region();
        return false;
    }
};

void checkCanvasUpdates() {
    Session engine;
    Canvas canvas(nullptr);
    canvas.setAttribute(Qt::WA_DontShowOnScreen);
    canvas.resize(940, 680);
    canvas.show();
    const QString line = "A=(0,0)\nB=(4,0)\ns=segment(A,B)";
    const auto initial = engine.request({{"op", "apply"}, {"source", line + "\nC=(2,0)"}});
    check(initial["reset"].toBool() && canvas.display(initial), "Missing initial canvas");
    const auto original = canvas.grab().toImage();

    auto noLabels = initial;
    QJsonArray geometry;
    for (const auto value : initial["upsert"].toArray()) {
        if (value.toObject()["layer"].toInt() != 3)
            geometry.append(value);
    }
    noLabels["upsert"] = geometry;
    check(canvas.display(noLabels) && canvas.grab().toImage() != original, "Point labels are invisible");
    check(canvas.display(initial), "Cannot restore full frame");

    QJsonObject move{{"op", "move"}, {"name", "C"}, {"x", 3}, {"y", 0.5}, {"preview", true}};
    const auto patch = engine.request(move);
    bool reusedLabel = false;
    for (const auto value : patch["upsert"].toArray()) {
        const auto part = value.toObject();
        if (part["layer"].toInt() == 3 && !part.contains("body"))
            reusedLabel = true;
    }
    check(reusedLabel, "Moving a label should reuse its outline");
    auto stale = patch;
    stale["base"] = -1;
    check(!canvas.display(stale) && canvas.grab().toImage() == original, "Stale update changed the canvas");

    QApplication::processEvents();
    PaintRecorder paints;
    canvas.installEventFilter(&paints);
    check(canvas.display(patch), "Cannot apply drag preview");
    QApplication::processEvents();
    canvas.removeEventFilter(&paints);
    const auto initialPoints = points(initial);
    check(paints.region.contains(location(canvas, initialPoints["C"]))
              && paints.region.contains(location(canvas, points(patch)["C"]))
              && !paints.region.contains(location(canvas, initialPoints["A"])),
          "Point movement must repaint the old and new locations only");

    const auto preview = canvas.grab().toImage();
    move["preview"] = false;
    check(preview != original && canvas.display(engine.request(move)) && canvas.grab().toImage() == preview,
          "Drag release did not reuse the preview");
    auto checkSnapshot = [&] {
        const auto incremental = canvas.grab().toImage();
        const auto snapshot = engine.request({{"op", "inspect"}});
        check(snapshot["reset"].toBool() && canvas.display(snapshot)
                  && canvas.grab().toImage() == incremental, "Incremental view differs from a full render");
    };
    checkSnapshot();
    canvas.resize(1120, 770);
    checkSnapshot();
    const auto resized = canvas.grab().toImage();
    const auto reduced = engine.request({{"op", "apply"}, {"source", line}});
    check(!reduced["remove"].toArray().isEmpty() && canvas.display(reduced)
              && canvas.grab().toImage() != resized, "Removing a point left stale ink");
    checkSnapshot();
}

void ctrlEnter(QPlainTextEdit *editor) {
    for (auto type : {QEvent::KeyPress, QEvent::KeyRelease}) {
        QKeyEvent event(type, Qt::Key_Return, Qt::ControlModifier);
        QApplication::sendEvent(editor, &event);
    }
    QApplication::processEvents();
}

void mouse(Canvas *canvas, QEvent::Type type, QPointF position) {
    auto button = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
    auto buttons = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
    QMouseEvent event(type, position, canvas->mapToGlobal(position), button, buttons, Qt::NoModifier);
    QApplication::sendEvent(canvas, &event);
}

// Opt-in timing, with no machine-dependent pass threshold. Include Qt painting
// and the child process round trip, excluding the window manager and display.
void benchmarkDrag(QPlainTextEdit *editor, Canvas *canvas, bool fanOut) {
    QStringList lines;
    for (int i = 0; i < (fanOut ? 256 : 512); ++i) {
        lines << QString("P%1=(%2,%3)").arg(i).arg(i % 20).arg(i / 20);
        if (fanOut && i)
            lines << QString("s%1=segment(P0,P%1)").arg(i);
    }
    const auto source = lines.join('\n');
    editor->setPlainText(source);
    ctrlEnter(editor);
    check(canvas->isEnabled(), "Benchmark source failed");
    Session reference;
    const auto anchors = points(reference.request({{"op", "apply"}, {"source", source}}));
    check(anchors.contains("P0"), "Missing benchmark handle");
    const auto start = location(*canvas, anchors["P0"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    QApplication::processEvents();

    PaintRecorder paints;
    canvas->installEventFilter(&paints);
    std::array<double, 100> times;
    QPointF target;
    for (int i = -5; i < int(times.size()); ++i) {
        paints.region = {};
        target = start + QPointF(24 + 2 * i, -16 - i);
        QElapsedTimer timer;
        timer.start();
        mouse(canvas, QEvent::MouseMove, target);
        QApplication::processEvents();
        const auto elapsed = timer.nsecsElapsed();
        check(!paints.region.isEmpty(), "Missing benchmark paint");
        if (i >= 0)
            times[i] = double(elapsed) / 1e6;
    }
    canvas->removeEventFilter(&paints);
    mouse(canvas, QEvent::MouseButtonRelease, target);
    check(editor->toPlainText() != source, "Benchmark drag did not commit");
    std::sort(times.begin(), times.end());
    std::printf("%s (100 frames, ms) median %.2f  p95 %.2f  max %.2f\n",
                fanOut ? "255 dependent segments" : "512 labeled points",
                (times[49] + times[50]) / 2, times[94], times.back());
}
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    configureApplication(app);
    Translations translations(app);
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto click = [&](const QString &id) {
        auto *button = studio.findChild<QPushButton *>(id);
        check(button && button->isEnabled(), "Button unavailable");
        button->click();
    };
    QApplication::processEvents();
    if (app.arguments().value(1) == "benchmark") {
        benchmarkDrag(editor, canvas, false);
        click("undo");
        benchmarkDrag(editor, canvas, true);
        return 0;
    }
    const bool chinese = QLocale().language() == QLocale::Chinese;
    auto *blank = studio.findChild<QPushButton *>("new");
    check(blank && blank->text() == (chinese ? "新建" : "New"), "Incorrect button language");
    check(canvas->isEnabled() && editor->toPlainText().isEmpty(), "Expected a blank document");
    auto place = [&](QPointF page) {
        const auto position = canvas->toWidget(page);
        mouse(canvas, QEvent::MouseButtonPress, position);
        mouse(canvas, QEvent::MouseButtonRelease, position);
    };
    const QPointF a(250, 320), b(650, 320), m(450, 320);
    click("point");
    place(a);
    place(b);
    click("segment");
    place(a);
    place(b);
    click("midpoint");
    place(a);
    place(b);
    click("circle");
    place(m);
    place(a);
    check(objects->topLevelItemCount() == 5 && editor->toPlainText().contains("circle(M, A)"),
          "Cannot construct a circle from a derived center");
    click("fit");
    for (int i = 0; i < 6; ++i)
        click("undo");
    check(!studio.isWindowModified() && editor->toPlainText().isEmpty(), "Undo to blank failed");
    click("new");

    editor->setFocus();
    const QString valid = "# Median and circles\nP = (0, 0)\nQ = (4, 0)\nR = (1, 3)\nM = midpoint(P, Q)\n\n"
                          "t = triangle(P, Q, R)\ns = segment(R, M)\n"
                          "inner = incircle(P, Q, R)\nouter = circumcircle(P, Q, R)";
    editor->setPlainText(valid);
    check(!canvas->isEnabled(), "Unapplied edits must lock the canvas");
    ctrlEnter(editor);
    check(canvas->isEnabled() && objects->topLevelItemCount() == 8, "Ctrl+Enter did not apply");
    if (app.arguments().size() > 1 && !app.arguments().at(1).startsWith("--"))
        check(studio.grab().save(app.arguments().at(1)), "Cannot save preview");
    const auto before = canvas->grab().toImage();
    editor->appendPlainText("X = (1,");
    const auto invalid = editor->toPlainText();
    ctrlEnter(editor);
    auto *notice = studio.findChild<QLabel *>("notice");
    const auto line = QString(chinese ? "第 %1 行" : "Line %1").arg(editor->blockCount());
    check(notice && notice->text().startsWith(line),
          "Engine diagnostics must use the desktop language");
    check(!canvas->isEnabled() && editor->toPlainText() == invalid && canvas->grab().toImage() == before,
          "Invalid source lost the draft or previous figure");
    click("restore");
    check(canvas->isEnabled() && editor->toPlainText() == valid, "Restore failed");

    Session reference;
    const auto scene = reference.request({{"op", "apply"}, {"source", valid}});
    const auto handles = points(scene);
    check(handles.size() == 4 && handles.contains("M") && !handles["M"]["free"].toBool(),
          "Expected three free points and a midpoint");
    const QPointF start = location(*canvas, handles["P"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(36, -44));
    check(canvas->grab().toImage() != before, "Drag preview did not change the canvas");
    mouse(canvas, QEvent::MouseMove, start + QPointF(60, -54));
    const auto preview = canvas->grab().toImage();
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    check(canvas->grab().toImage() == preview, "Release changed the drag framing");
    const auto moved = editor->toPlainText();
    check(moved != valid, "Drag did not update source");
    click("undo");
    check(editor->toPlainText() == valid, "One undo did not revert the whole drag");
    click("redo");
    check(editor->toPlainText() == moved, "Redo failed");
    QTemporaryDir folder;
    check(folder.isValid(), "Missing temporary directory");
    const auto file = folder.filePath("图稿.json");
    const auto svg = folder.filePath("中线.svg");
    editor->appendPlainText("# 中线与圆");
    const auto saved = editor->toPlainText();
    check(studio.saveFile(file) && !studio.isWindowModified(), "Native save failed");
    check(!studio.exportFile(file), "Export must protect the native document");
    const auto expected = chinese ? "请选择其他文件，以免覆盖图稿。"
                                  : "Choose a different file to avoid overwriting the drawing.";
    check(notice && notice->text() == expected, "Incorrect error language");
    check(studio.exportFile(svg), "SVG export failed");
    auto read = [](const QString &path) {
        QFile input(path);
        check(input.open(QIODevice::ReadOnly), "Cannot open saved file");
        return input.readAll();
    };
    const auto exported = read(svg);
    check(exported.startsWith("<svg ") && exported.contains("<path "), "Missing vector labels");
    click("new");
    check(studio.openFile(file) && editor->toPlainText() == saved, "Reopening lost source");
    check(studio.exportFile(svg) && read(svg) == exported, "Reopening changed the SVG");
    check(!studio.openFile(svg) && editor->toPlainText() == saved, "Invalid input replaced the drawing");
    editor->appendPlainText("X=invalid");
    check(!studio.saveFile(file) && editor->toPlainText().endsWith("X=invalid"), "Invalid draft was lost");
    click("restore");
    check(studio.openFile(file) && editor->toPlainText() == saved, "Invalid draft overwrote the file");
    checkCanvasUpdates();
    qInfo("GraphType UI smoke passed");
}
