// Runs against the real sibling engine. Usage: GraphTypeSmoke [screenshot.png] [--language locale].
#include "test_helpers.h"
#include "theme.h"
#include "translations.h"

#include <QAbstractButton>
#include <QAction>
#include <QFile>
#include <QJsonDocument>
#include <QLabel>
#include <QLocale>
#include <QPaintEvent>
#include <QPushButton>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QSettings>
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

    auto malformed = initial;
    auto entries = malformed["upsert"].toArray();
    for (auto entry : entries) {
        auto label = entry.toObject();
        if (label["layer"].toInt() == 3) {
            const QJsonObject incomplete{{"d", QJsonArray{0, 0, 0, 3, 12, 16}}, {"fill", "#123456"}};
            label["body"] = QJsonObject{{"paths", QJsonArray{incomplete}}};
            entry = label;
            break;
        }
    }
    malformed["upsert"] = entries;
    check(!canvas.display(malformed) && canvas.grab().toImage() == original,
          "An incomplete cubic curve changed the last valid frame");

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

    // A long note spans many pipe reads. Verify the last vector and the next response too.
    const auto paragraph = QString("AV ").repeated(120);
    const auto text = "A=(0,0)\nn=text(A,\"" + paragraph + "\",440,left,-15,14)";
    const auto note = request(engine, {{"op", "apply"}, {"source", text}});
    check(note["ok"].toBool() && canvas.display(note), "Cannot display the multiline text frame");
    qsizetype glyphs = 0;
    for (const auto item : note["upsert"].toArray()) {
        const auto part = item.toObject();
        if (part["label"].toObject()["name"] == "n")
            glyphs = part["body"].toObject()["paths"].toArray().size();
    }
    check(glyphs == 240, "Incomplete text vectors from the drawing engine");
    checkSnapshot();
}

bool fileAction(Studio &studio, auto action, const QString &path, const auto &...options) {
    std::optional<bool> result;
    (studio.*action)(path, options..., [&](bool ok) { result = ok; });
    waitIdle(studio);
    check(result.has_value(), "File operation did not complete");
    return *result;
}

void checkInspector(Studio &studio, const QJsonObject &scene, const QString &screenshot,
                    const auto &place, const auto &click) {
    auto *canvas = studio.findChild<Canvas *>();
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    const bool chinese = QLocale().language() == QLocale::Chinese;
    const auto handles = points(scene);
    const auto valid = editor->toPlainText();
    auto page = [&](const QString &name) {
        return QPointF(handles[name]["px"].toDouble(), handles[name]["py"].toDouble());
    };
    auto selected = [&] {
        return objects->currentItem() ? objects->currentItem()->text(0) : QString();
    };
    auto *measure = studio.findChild<QLabel *>("measure");
    tabs->setCurrentIndex(0);
    place((page("R") + page("M")) / 2);
    check(selected() == "s" && measure && measure->text() == "3.16228", "Segment selection or length failed");
    click("locate");
    check(tabs->currentIndex() == 1 && editor->textCursor().blockNumber() == 7, "Wrong segment declaration");
    place((page("P") + page("R")) / 2);
    check(selected() == "t", "Cannot select triangle edge");
    place({40, 40});
    check(selected().isEmpty() && editor->extraSelections().isEmpty(), "Empty space did not clear selection");
    const auto inner = scene["objects"].toArray().at(6).toObject().value("id").toInteger();
    QPointF rim;
    for (const auto value : scene["upsert"].toArray()) {
        const auto part = value.toObject();
        if (part["id"].toInteger() == inner && part["layer"].toInt() == 0) {
            const auto circle = part["body"].toObject()["circle"].toArray();
            rim = {circle.at(0).toDouble() + circle.at(2).toDouble(), circle.at(1).toDouble()};
        }
    }
    place(rim);
    check(selected() == "inner" && editor->extraSelections().size() == 1
              && editor->extraSelections().first().cursor.blockNumber() == 8
              && editor->textCursor().blockNumber() == 7, "Circle selection must highlight without moving the cursor");
    const auto position = editor->cursorRect().center();
    mouse(editor->viewport(), QEvent::MouseButtonPress, position);
    mouse(editor->viewport(), QEvent::MouseButtonRelease, position);
    check(selected() == "s", "Clicking the existing cursor position must reselect its declaration");
    place(rim);
    click("locate");
    if (chinese)
        tabs->setCurrentIndex(0);
    QApplication::processEvents();
    const auto links = studio.findChildren<QPushButton *>("input");
    for (auto *link : links) {
        const auto center = link->mapTo(&studio, link->rect().center());
        check(link->isEnabled() && studio.childAt(center) == link, "An input button is obscured");
    }
    if (!screenshot.isEmpty() && !screenshot.startsWith("--"))
        check(studio.grab().save(screenshot), "Cannot save preview");

    const auto initialColor = canvas->grab().toImage();
    const auto swatches = studio.findChildren<QPushButton *>("swatch");
    check(swatches.size() >= 4, "Missing preset colors");
    swatches.at(3)->click();
    check(!swatches.at(0)->isEnabled(), "A pending operation must lock property edits");
    waitIdle(studio);
    check(canvas->grab().toImage() != initialColor && selected() == "inner" && editor->toPlainText() == valid,
          "Recoloring must preserve the declaration and selection");
    QTemporaryDir output;
    QFile svg(output.filePath("styled.svg"));
    check(output.isValid() && fileAction(studio, &Studio::exportFile, svg.fileName(), "svg") && svg.open(QIODevice::ReadOnly),
          "Cannot export the recolored circle");
    const auto color = swatches.at(3)->property("shade").value<QColor>();
    check(svg.readAll().contains("stroke=\"" + color.name().toLatin1() + "\""), "SVG lost the selected stroke");
    click("undo");
    check(canvas->grab().toImage() == initialColor, "Undo did not restore circle color");
    for (int i = 0; i < links.size(); ++i) {
        links.at(i)->click();
        check(selected() == QString("PQR").mid(i, 1), "Cannot follow an input to its point");
        place(rim);
    }

    tabs->setCurrentIndex(1);
    click("sidebar");
    check(!tabs->isVisible(), "Cannot hide the sidebar");
    click("sidebar");
    check(tabs->isVisible() && selected() == "inner", "Restoring the sidebar lost the selection");
    auto changed = valid;
    changed.replace("P = (0, 0)", "P = (-1, 0)").replace("R = (1, 3)", "R = (1, 4)");
    editor->setPlainText(changed);
    click("apply");
    objects->setCurrentItem(objectItem(objects, "Q"));
    click("undo");
    check(editor->toPlainText() == valid && selected() == "Q" && editor->extraSelections().size() == 1
              && editor->extraSelections().first().cursor.blockNumber() == 2,
          "Undo across declarations detached the highlight from its line");
    place(page("P"));
    check(selected() == "P", "Point must take priority over overlapping outlines");
}
}

int main(int argc, char **argv) {
    QApplication app(argc, argv);
    if(qEnvironmentVariableIsSet("GRAPHTYPE_TEST_LOG")) qInstallMessageHandler([](QtMsgType type,const QMessageLogContext &,const QString &message){
        QFile log(qEnvironmentVariable("GRAPHTYPE_TEST_LOG"));
        if(log.open(QIODevice::WriteOnly|QIODevice::Append)){log.write(message.toUtf8()+"\n");log.flush();}
        if(type==QtFatalMsg) std::abort();
    });
    QTemporaryDir testSettings;
    check(testSettings.isValid(), "Cannot isolate test preferences");
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat,QSettings::UserScope,testSettings.path());
    app.setOrganizationName("texbrains");
    app.setApplicationName("GraphType");
    const auto startupTheme = qEnvironmentVariable("GRAPHTYPE_TEST_THEME_START", "light");
    QSettings().setValue("workspace/theme", startupTheme);
    configureApplication(app);
    check(Theme::controller().mode() == Theme::modeFromKey(startupTheme), "Startup theme preference ignored");
    Translations translations(app);
    const auto exitFixture = qEnvironmentVariable("GRAPHTYPE_TEST_EXIT_FIXTURE");
    if (!exitFixture.isEmpty())
        return autosaveExitChild(exitFixture, qEnvironmentVariable("GRAPHTYPE_TEST_EXIT_MODE"));
    if (qEnvironmentVariableIsSet("GRAPHTYPE_TEST_DU2_ONLY")) {
        checkSelectionConstruction2();
        qInfo("GraphType DU-2 smoke passed");
        return 0;
    }
    if (qEnvironmentVariableIsSet("GRAPHTYPE_TEST_CLOSEOUT_ONLY")) {
        checkReviewCloseout();
        checkLanguageSwitch();
        qInfo("GraphType review closeout smoke passed");
        return 0;
    }
    if (qEnvironmentVariableIsSet("GRAPHTYPE_TEST_THEME_ONLY")) {
        checkTheme();
        qInfo("GraphType theme smoke passed");
        return 0;
    }
    Studio studio;
    // The offscreen platform needs a mapped virtual window to dispatch keyboard shortcuts.
    studio.setAttribute(Qt::WA_DontShowOnScreen, app.platformName() != "offscreen");
    studio.show();
    check(!studio.windowIcon().pixmap(32).isNull(), "Cannot display the application icon");
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *objects = studio.findChild<QTreeWidget *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    auto click = [&](const QString &id) {
        auto *button = studio.findChild<QAbstractButton *>(id);
        check(button && button->isEnabled(), "Button unavailable");
        button->click();
        waitIdle(studio);
    };
    waitIdle(studio);
    const bool chinese = QLocale().language() == QLocale::Chinese;
    auto *blank = studio.findChild<QAction *>("new");
    check(blank && blank->isEnabled() && blank->text() == (chinese ? "新建" : "New"), "Incorrect menu language");
    auto *textTool = studio.findChild<QAction *>("text");
    check(textTool && textTool->text() == (chinese ? "文字" : "Text"), "Incorrect text tool language");
    check(tabs && tabs->tabText(1) == (chinese ? "源码" : "Source"), "Incorrect source tab language");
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
    check(objectCount(objects) == 5 && editor->toPlainText().contains("circle(M, A)"),
          "Cannot construct a circle from a derived center");
    const auto links = studio.findChildren<QPushButton *>("input");
    check(links.size() == 3 && links[0]->text() == (chinese ? "圆心 M" : "Center M")
              && links[1]->text() == (chinese ? "经过 A" : "Through A") && !links[2]->isVisible(),
          "Circle properties must distinguish the center and the point on the circle");
    const auto beforeFit = editor->toPlainText();
    click("fitView");
    check(editor->toPlainText() == beforeFit, "Fitting the view modified source");
    auto *fitPaper = studio.findChild<QAction *>("fit");
    check(fitPaper && fitPaper->isEnabled(), "Paper composition command unavailable");
    fitPaper->trigger();
    waitIdle(studio);
    for (int i = 0; i < 6; ++i)
        click("undo");
    check(!studio.isWindowModified() && editor->toPlainText().isEmpty(), "Undo to blank failed");
    blank->trigger();
    waitIdle(studio);

    tabs->setCurrentIndex(1);
    editor->setFocus();
    const QString valid = "# Median and circles\nP = (0, 0)\nQ = (4, 0)\nR = (1, 3)\nM = midpoint(P, Q)\n\n"
                          "t = triangle(P, Q, R)\ns = segment(R, M)\n"
                          "inner = incircle(P, Q, R)\nouter = circumcircle(P, Q, R)";
    editor->setPlainText(valid);
    check(!canvas->isEnabled(), "Unapplied edits must lock the canvas");
    ctrlEnter(editor);
    waitIdle(studio);
    check(canvas->isEnabled() && objectCount(objects) == 8, "Ctrl+Enter did not apply");
    Session reference;
    const auto scene = request(reference, {{"op", "apply"}, {"source", valid}});
    const auto handles = points(scene);
    check(handles.size() == 4 && handles.contains("M") && !handles["M"]["free"].toBool(),
          "Expected three free points and a midpoint");
    checkInspector(studio, scene, app.arguments().value(1), place, click);
    checkInteractions(studio, scene);
    const auto before = canvas->grab().toImage();
    editor->appendPlainText("X = (1,");
    check(editor->extraSelections().isEmpty() && !tabs->isTabEnabled(0) && !links[0]->isEnabled(),
          "A draft must suspend declaration tracking and property editing");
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

    const QPointF start = location(*canvas, handles["P"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPointF(36, -44));
    waitIdle(studio);
    check(canvas->grab().toImage() != before, "Drag preview did not change the canvas");
    for (const auto id : {"open", "export", "shortcuts", "sidebar"})
        check(!studio.findChild<QAction *>(id)->isEnabled(), "A command could interrupt the drag before release");
    mouse(canvas, QEvent::MouseMove, start + QPointF(60, -54));
    waitIdle(studio);
    const auto preview = canvas->grab().toImage();
    mouse(canvas, QEvent::MouseButtonRelease, start + QPointF(60, -54));
    waitIdle(studio);
    check(canvas->grab().toImage() == preview, "Release changed the drag framing");
    check(studio.findChild<QAction *>("export")->isEnabled(), "Release did not restore export");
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
    const auto queued = folder.filePath("after-release.gtype");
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
    const auto file = folder.filePath("图稿.gtype");
    const auto svg = folder.filePath("中线.svg");
    editor->appendPlainText("# 中线与圆");
    const auto saved = editor->toPlainText();
    check(fileAction(studio, &Studio::saveFile, file) && !studio.isWindowModified(), "Native save failed");
    check(!fileAction(studio, &Studio::exportFile, file, "svg"), "Export must protect the native document");
    const auto expected = chinese ? "请选择其他文件，以免覆盖图稿。"
                                  : "Choose a different file to avoid overwriting the drawing.";
    check(notice && notice->text() == expected, "Incorrect error language");
    check(fileAction(studio, &Studio::exportFile, svg, "svg"), "SVG export failed");
    auto read = [](const QString &path) {
        QFile input(path);
        check(input.open(QIODevice::ReadOnly), "Cannot open saved file");
        return input.readAll();
    };
    const auto exported = read(svg);
    check(exported.startsWith("<svg ") && exported.contains("<path "), "Missing vector labels");
    blank->trigger();
    waitIdle(studio);
    check(fileAction(studio, &Studio::openFile, file) && editor->toPlainText() == saved, "Reopening lost source");
    check(fileAction(studio, &Studio::exportFile, svg, "svg") && read(svg) == exported, "Reopening changed the SVG");
    check(!fileAction(studio, &Studio::openFile, svg) && editor->toPlainText() == saved, "Invalid input replaced the drawing");
    editor->appendPlainText("X=invalid");
    check(!fileAction(studio, &Studio::saveFile, file) && editor->toPlainText().endsWith("X=invalid"), "Invalid draft was lost");
    click("restore");
    check(fileAction(studio, &Studio::openFile, file) && editor->toPlainText() == saved, "Invalid draft overwrote the file");
    checkCanvasUpdates();
    checkSourceFolding();
    checkSourcePolicy();
    checkDocumentTransactions();
    checkDiagnosticBundle();
    checkNumericalDialogs();
    checkRegionDialogs();
    checkCurveOperationDialogs();
    checkWindowPlacement();
    checkPublicationRegion();
    checkFreeCanvas();
    checkMultiInspector();
    checkP0BatchWorkspace();
    checkArrangement();
    checkSnapping();
    checkPrintPreview();
    checkFileDrop();
    checkFileAssociation();
    checkLanguageSwitch();
    checkWorkspace(studio);
    checkObjectState();
    checkDeletion();
    checkConstructionTools();
    checkPathTools();
    checkDirectDrawing();
    checkDirectConstruction1B();
    checkSelectionConstruction2();
    checkStyles();
    checkFeedback();
    checkTheme();
    checkReviewCloseout();
    checkRecovery();
    checkAutosaveDialog();
    qInfo("GraphType UI smoke passed");
}
