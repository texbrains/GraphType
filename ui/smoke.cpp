// Runs against the real sibling engine. Usage: GraphTypeSmoke [screenshot.png|benchmark] [--language locale].
#include "benchmark.h"
#include "test_helpers.h"
#include "theme.h"
#include "translations.h"

#include <QFile>
#include <QJsonDocument>
#include <QLabel>
#include <QLocale>
#include <QPaintEvent>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTreeWidget>

namespace {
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
    const auto initial = request(engine, {{"op", "apply"}, {"source", line + "\nC=(2,0)"}});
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
    const auto patch = request(engine, move);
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
    check(preview != original && canvas.display(request(engine, move)) && canvas.grab().toImage() == preview,
          "Drag release did not reuse the preview");
    auto checkSnapshot = [&] {
        const auto incremental = canvas.grab().toImage();
        const auto snapshot = request(engine, {{"op", "inspect"}});
        check(snapshot["reset"].toBool() && canvas.display(snapshot)
                  && canvas.grab().toImage() == incremental, "Incremental view differs from a full render");
    };
    checkSnapshot();
    canvas.resize(1120, 770);
    checkSnapshot();
    const auto resized = canvas.grab().toImage();
    const auto reduced = request(engine, {{"op", "apply"}, {"source", line}});
    check(!reduced["remove"].toArray().isEmpty() && canvas.display(reduced)
              && canvas.grab().toImage() != resized, "Removing a point left stale ink");
    checkSnapshot();
}


bool fileAction(Studio &studio, void (Studio::*action)(const QString &, Studio::Completion),
                const QString &path) {
    std::optional<bool> result;
    (studio.*action)(path, [&](bool ok) { result = ok; });
    waitIdle(studio);
    check(result.has_value(), "File operation did not complete");
    return *result;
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
        waitIdle(studio);
    };
    waitIdle(studio);
    if (app.arguments().value(1) == "benchmark") {
        benchmarkDrag(studio);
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
        waitIdle(studio);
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
    waitIdle(studio);
    check(canvas->isEnabled() && objects->topLevelItemCount() == 8, "Ctrl+Enter did not apply");
    if (app.arguments().size() > 1 && !app.arguments().at(1).startsWith("--"))
        check(studio.grab().save(app.arguments().at(1)), "Cannot save preview");
    const auto before = canvas->grab().toImage();
    editor->appendPlainText("X = (1,");
    const auto invalid = editor->toPlainText();
    ctrlEnter(editor);
    waitIdle(studio);
    auto *notice = studio.findChild<QLabel *>("notice");
    const auto line = QString(chinese ? "第 %1 行" : "Line %1").arg(editor->blockCount());
    check(notice && notice->text().startsWith(line),
          "Engine diagnostics must use the desktop language");
    check(!canvas->isEnabled() && editor->toPlainText() == invalid && canvas->grab().toImage() == before,
          "Invalid source lost the draft or previous figure");
    click("restore");
    check(canvas->isEnabled() && editor->toPlainText() == valid, "Restore failed");

    Session reference;
    const auto scene = request(reference, {{"op", "apply"}, {"source", valid}});
    const auto handles = points(scene);
    check(handles.size() == 4 && handles.contains("M") && !handles["M"]["free"].toBool(),
          "Expected three free points and a midpoint");
    const QPointF start = location(*canvas, handles["P"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(36, -44));
    waitIdle(studio);
    check(canvas->grab().toImage() != before, "Drag preview did not change the canvas");
    mouse(canvas, QEvent::MouseMove, start + QPointF(60, -54));
    waitIdle(studio);
    const auto preview = canvas->grab().toImage();
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    waitIdle(studio);
    check(canvas->grab().toImage() == preview, "Release changed the drag framing");
    const auto moved = editor->toPlainText();
    check(moved != valid, "Drag did not update source");
    click("undo");
    check(editor->toPlainText() == valid, "One undo did not revert the whole drag");
    click("redo");
    check(editor->toPlainText() == moved, "Redo failed");
    QTemporaryDir folder;
    check(folder.isValid(), "Missing temporary directory");

    click("undo");
    // Without pumping the event loop, only the first request can be in flight.
    int previews = 0;
    const auto subscription = QObject::connect(&studio, &Studio::previewApplied, &studio,
                                                [&](double, double) { ++previews; });
    mouse(canvas, QEvent::MouseButtonPress, start);
    for (int i = 0; i < 40; ++i)
        mouse(canvas, QEvent::MouseMove, start + QPointF(21 + i, -54));
    check(!studio.idle() && previews == 0, "Input waited for an engine response");
    waitIdle(studio);
    check(previews == 2 && canvas->grab().toImage() == preview && editor->toPlainText() == valid,
          "Rapid moves must keep the latest preview without committing");
    mouse(canvas, QEvent::MouseMove, start + QPointF(30, -24));
    mouse(canvas, QEvent::MouseMove, start + QPointF(50, -26));
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    const auto queued = folder.filePath("after-release.json");
    check(fileAction(studio, &Studio::saveFile, queued), "Save queued behind release failed");
    QObject::disconnect(subscription);
    QFile snapshot(queued);
    check(previews == 3 && editor->toPlainText() == moved && snapshot.open(QIODevice::ReadOnly)
              && QJsonDocument::fromJson(snapshot.readAll()).object()["source"] == moved,
          "A pending preview superseded release or save used an older position");
    click("undo");
    check(editor->toPlainText() == valid, "Coalesced drag created multiple undo entries");

    // Start another gesture before the first acknowledgement reaches the UI.
    const auto second = location(*canvas, handles["Q"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(20, -24));
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    mouse(canvas, QEvent::MouseButtonPress, second);
    mouse(canvas, QEvent::MouseMove, second + QPointF(-17, -25));
    mouse(canvas, QEvent::MouseButtonRelease, second + QPointF(-35, -50));
    waitIdle(studio);
    check(editor->toPlainText() != moved, "Second drag did not commit");
    click("undo");
    check(editor->toPlainText() == moved, "A later gesture replaced the previous release");
    click("undo");
    check(editor->toPlainText() == valid, "Two rapid drags must commit in order");

    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(35, -44));
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(1e7, 0));
    waitIdle(studio);
    check(canvas->grab().toImage() == before && editor->toPlainText() == valid,
          "Rejected release did not restore the committed scene");
    click("redo");
    check(editor->toPlainText() == moved, "Rejected release changed history");
    const auto file = folder.filePath("图稿.json");
    const auto svg = folder.filePath("中线.svg");
    editor->appendPlainText("# 中线与圆");
    const auto saved = editor->toPlainText();
    check(fileAction(studio, &Studio::saveFile, file) && !studio.isWindowModified(), "Native save failed");
    check(!fileAction(studio, &Studio::exportFile, file), "Export must protect the native document");
    const auto expected = chinese ? "请选择其他文件，以免覆盖图稿。"
                                  : "Choose a different file to avoid overwriting the drawing.";
    check(notice && notice->text() == expected, "Incorrect error language");
    check(fileAction(studio, &Studio::exportFile, svg), "SVG export failed");
    auto read = [](const QString &path) {
        QFile input(path);
        check(input.open(QIODevice::ReadOnly), "Cannot open saved file");
        return input.readAll();
    };
    const auto exported = read(svg);
    check(exported.startsWith("<svg ") && exported.contains("<path "), "Missing vector labels");
    click("new");
    check(fileAction(studio, &Studio::openFile, file) && editor->toPlainText() == saved, "Reopening lost source");
    check(fileAction(studio, &Studio::exportFile, svg) && read(svg) == exported, "Reopening changed the SVG");
    check(!fileAction(studio, &Studio::openFile, svg) && editor->toPlainText() == saved, "Invalid input replaced the drawing");
    editor->appendPlainText("X=invalid");
    check(!fileAction(studio, &Studio::saveFile, file) && editor->toPlainText().endsWith("X=invalid"), "Invalid draft was lost");
    click("restore");
    check(fileAction(studio, &Studio::openFile, file) && editor->toPlainText() == saved, "Invalid draft overwrote the file");
    checkCanvasUpdates();
    qInfo("GraphType UI smoke passed");
}
