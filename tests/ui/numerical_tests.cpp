#include "test_helpers.h"
#include "editor/source_editor.h"
#include "inspector.h"
#include "math_preview.h"

#include <QAction>
#include <QComboBox>
#include <QDialog>
#include <QFile>
#include <QFrame>
#include <QJsonDocument>
#include <QInputDialog>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QPushButton>
#include <QSettings>
#include <QSlider>
#include <QStyleOptionSlider>
#include <QCheckBox>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QSignalSpy>
#include <QTest>
#include <QTextBlock>
#include <algorithm>
#include <cmath>

namespace {
QDialog *openMath(Studio &studio, int tab) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    auto *action = studio.findChild<QAction *>("math");
    check(action && action->isEnabled(), "Math command not available");
    action->trigger();
    auto *dialog = studio.findChild<QDialog *>("mathDialog");
    check(dialog && dialog->isVisible(), "Math dialog did not open");
    dialog->findChild<QTabWidget *>("mathTabs")->setCurrentIndex(tab);
    return dialog;
}

void enter(QDialog *dialog, const char *id, const QString &text) {
    auto *field = dialog->findChild<QLineEdit *>(id);
    check(field != nullptr, "Math text field missing");
    field->setText(text);
}

void number(QDialog *dialog, const char *id, double value) {
    enter(dialog, id, QString::number(value, 'g', 17));
}

void insert(QDialog *dialog, Studio &studio) {
    dialog->findChild<QPushButton *>("mathInsert")->click();
    waitIdle(studio);
    QApplication::processEvents();
    auto *remaining = studio.findChild<QDialog *>("mathDialog");
    check(!remaining || !remaining->isVisible(), "Math dialog failed to submit");
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
}

bool fileAction(Studio &studio, void (Studio::*action)(const QString &, Studio::Completion),
                const QString &filename) {
    std::optional<bool> done;
    (studio.*action)(filename, [&](bool ok) { done = ok; });
    waitFor([&] { return done.has_value(); }, "Numerical fixture file operation did not finish");
    return *done;
}

MathPreview *nativePreview(QDialog *dialog, const char *id) {
    auto *preview = dynamic_cast<MathPreview *>(dialog->findChild<QLabel *>(id));
    check(preview != nullptr, "Native math preview missing");
    return preview;
}

void waitNativePreview(QDialog *dialog, const char *id) {
    auto *preview = nativePreview(dialog, id);
    waitFor([&] { return preview->pathCount() > 0; }, "Automatic native math preview did not arrive");
    check(preview->pixmap().isNull() && !preview->toolTip().isEmpty()
          && preview->accessibleName() == preview->toolTip(),
          "Expression preview used a pixmap or lost accessibility");
}

// Delay actual engine replies, not fake math, to force an in-flight request
// to overlap with typing, a modal close and an accepted edit.
class PreviewDelayEngine final : public Engine {
public:
    struct Response {
        quint64 generation, ticket;
        QJsonObject object;
    };

    PreviewDelayEngine() : backend(makeEngine()) {
        connect(backend.get(), &Engine::reply, this, [this](quint64 generation, quint64 ticket, const QJsonObject &object) {
            if (ticket == previewTicket) held = Response{generation, ticket, object};
            else emit reply(generation, ticket, object);
        });
        connect(backend.get(), &Engine::lost, this, &Engine::lost);
    }

    void send(quint64 generation, quint64 ticket, const QJsonObject &command) override {
        if (command["op"] == "curvePreview") {
            previewTicket = ticket;
            commands.append(command);
        }
        backend->send(generation, ticket, command);
    }

    void release() {
        check(held.has_value(), "No delayed engine preview");
        const auto result = std::exchange(held, std::nullopt).value();
        emit reply(result.generation, result.ticket, result.object);
    }

    QList<QJsonObject> commands;
    std::optional<Response> held;

private:
    std::unique_ptr<Engine> backend;
    quint64 previewTicket = 0;
};

void checkLiveNativePreview() {
    auto backend = std::make_unique<PreviewDelayEngine>();
    auto *engine = backend.get();
    Studio studio(std::move(backend));
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *panel = studio.findChild<Inspector *>();
    auto *source = panel->source;
    auto *notice = studio.findChild<QLabel *>("notice");
    const auto before = source->sourceText();
    auto *dialog = openMath(studio, 7);
    auto *preview = nativePreview(dialog, "functionMathPreview");
    check(!dialog->findChild<QPushButton *>("functionPreview"), "Manual function preview button remains");
    waitFor([&] { return engine->held.has_value(); }, "Initial expression preview did not start automatically");
    const auto first = engine->held->object;
    check(first["ok"].toBool() && !first.contains("svg")
          && first["bounds"].toArray().size() == 4
          && !first["body"].toObject()["paths"].toArray().isEmpty(),
          "Preview engine did not return native filled path data");

    // Debounce rapid edits and replace a stale in-flight result. A full
    // timeout while the engine is busy must still deliver the final value.
    enter(dialog, "functionExpression", "sin(");
    enter(dialog, "functionName", "Live");
    enter(dialog, "functionExpression", "x^3+17");
    QDeadlineTimer debounce(360);
    waitFor([&] { return debounce.hasExpired(); }, "Debounce wait failed");
    check(engine->commands.size() == 1 && preview->pathCount() == 0,
          "Live preview was not coalesced while a request was in flight");
    engine->release();
    waitFor([&] { return engine->held.has_value() && engine->commands.size() == 2; },
            "Latest preview was dropped while the session was busy");
    check(engine->commands.last()["name"] == "Live"
          && engine->commands.last()["expressions"].toArray().first() == "x^3+17"
          && preview->pathCount() == 0,
          "A stale preview overwrote the latest expression");
    const auto expectedLatex = engine->held->object["latex"].toString();
    engine->release();
    waitNativePreview(dialog, "functionMathPreview");
    check(preview->toolTip() == expectedLatex && source->sourceText() == before,
          "Latest native preview did not match engine output or changed source");
    // The displayed preview is vector ink, not just a populated response.
    const auto image = preview->grab().toImage();
    int darkInk = 0;
    for (int y = 5; y + 5 < image.height(); ++y)
        for (int x = 5; x + 5 < image.width(); ++x) {
            const auto pixel = image.pixelColor(x, y);
            if (pixel.red() < 100 && pixel.green() < 100 && pixel.blue() < 150)
                ++darkInk;
        }
    check(darkInk > 5, "Native preview did not paint visible math ink");

    const auto acceptedNotice = notice->text();
    enter(dialog, "functionExpression", "sin(");
    waitFor([&] { return engine->held.has_value(); }, "Invalid preview was not requested");
    const auto error = engine->held->object["error"].toString();
    check(!error.isEmpty() && !engine->held->object["ok"].toBool(), "Invalid preview was accepted");
    engine->release();
    waitIdle(studio);
    check(preview->pathCount() == 0 && preview->text() == error
          && preview->toolTip().isEmpty() && notice->text() == acceptedNotice
          && source->sourceText() == before,
          "Invalid live preview leaked into the accepted drawing or retained stale ink");

    enter(dialog, "functionExpression", "x+1");
    waitFor([&] { return engine->held.has_value(); }, "Closing-dialog preview did not start");
    dialog->reject();
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    engine->release();
    waitIdle(studio);
    check(source->sourceText() == before, "Closing an in-flight preview modified source");

    dialog = openMath(studio, 7);
    enter(dialog, "functionName", "F");
    enter(dialog, "functionExpression", "x");
    insert(dialog, studio); // close before the debounce timer can fire
    check(source->sourceText().contains("F = function(x, x)"), "Could not insert test function");
    panel->findChild<QPushButton *>("expressionEdit")->click();
    auto *editor = panel->findChild<QDialog *>("expressionEditDialog");
    check(editor && editor->isVisible(), "Could not open delayed function editor");
    waitFor([&] { return engine->held.has_value(); }, "Function editor initial preview did not start");
    enter(editor, "numericExpression0", "x+3");
    editor->findChild<QPushButton *>("expressionApply")->click();
    engine->release();
    waitIdle(studio);
    check(source->sourceText().contains("F = function(x, x+3)")
          && studio.findChild<QAction *>("undo")->isEnabled(),
          "Clicking OK during a preview lost the actual edit");
    studio.findChild<QAction *>("undo")->trigger();
    waitIdle(studio);
    check(source->sourceText().contains("F = function(x, x)"), "Live preview introduced an extra undo entry");
}

void checkGeometryNumericalLinks() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *panel = studio.findChild<Inspector *>();
    auto *source = panel->source;
    auto *objects = panel->objects;
    auto *canvas = studio.findChild<Canvas *>();
    auto *measure = panel->findChild<QLabel *>("measure");
    auto *expression = panel->findChild<QLabel *>("curveExpression");
    auto select = [&](const QString &name) {
        panel->select(objectItem(objects, name)->data(0, Qt::UserRole).toLongLong());
        check(panel->selectedNames() == QStringList{name}, "Unexpected linked-geometry selection");
    };
    auto run = [&](const char *id) {
        auto *action = studio.findChild<QAction *>(id);
        check(action && action->isEnabled(), "Linked-geometry action unavailable");
        action->trigger();
        waitIdle(studio);
    };
    const bool chinese = QLocale().language() == QLocale::Chinese;
    source->setPlainText("A=(0,0)\nB=(3,4)\nC=(0,4)\ns=segment(A,B)\nc=circle(A,B)\nT=triangle(A,B,C)\nr=rightangle(B,C,A)");
    run("apply");
    select("s");
    auto *dialog = openMath(studio, 5);
    auto *target = dialog->findChild<QComboBox *>("geometryTarget");
    auto *accessor = dialog->findChild<QComboBox *>("geometryAccessor");
    check(target->currentData() == "s" && accessor->count() == 1 && accessor->currentData() == "length",
          "Geometry value dialog did not filter the selected segment's supported quantity");
    target->setCurrentIndex(target->findData("c"));
    check(accessor->count() == 1 && accessor->currentData() == "radius", "Circle offered an unsupported getter");
    target->setCurrentIndex(target->findData("A"));
    check(accessor->count() == 2 && accessor->findData("xcoord") >= 0 && accessor->findData("ycoord") >= 0,
          "Point coordinates missing in getter picker");
    target->setCurrentIndex(target->findData("s"));
    enter(dialog, "geometryName", "L");
    insert(dialog, studio);
    check(source->sourceText().contains("L = length(s)") && measure->text() == "5" &&
          expression->text() == "length(s)" && objectItem(objects, "L")->text(1) ==
             (chinese ? "几何量" : "Geometry value") &&
          !studio.findChild<QAction *>("style")->isEnabled() && !panel->findChild<QPushButton *>("expressionEdit")->isVisible(),
          "Geometry value lost its type, raw value, dependency or read-only state");
    dialog = openMath(studio, 5);
    target = dialog->findChild<QComboBox *>("geometryTarget");
    target->setCurrentIndex(target->findData("r"));
    accessor = dialog->findChild<QComboBox *>("geometryAccessor");
    check(accessor->currentData() == "anglevalue", "Angle getter unavailable");
    enter(dialog, "geometryName", "alpha");
    insert(dialog, studio);
    check(std::abs(measure->text().toDouble() - std::acos(-1.) / 2.) < 1e-8,
          "Angle value uses display degrees instead of radians");

    dialog = openMath(studio, 0);
    enter(dialog, "scalarName", "b");
    enter(dialog, "scalarExpression", "");
    auto *namedValue = dialog->findChild<QComboBox *>("scalarExpressionValue");
    const int l = namedValue->findData("L");
    check(l >= 0, "Named geometry value missing from expression reference menu");
    namedValue->setCurrentIndex(l);
    emit namedValue->activated(l);
    check(dialog->findChild<QLineEdit *>("scalarExpression")->text() == "L", "Named value picker did not insert source token");
    enter(dialog, "scalarExpression", "L*2");
    insert(dialog, studio);
    check(measure->text() == "10", "Scalar did not consume geometry value");

    // Direct scalar expression editing is transactional and retains invalid input.
    panel->findChild<QPushButton *>("expressionEdit")->click();
    auto *editor = panel->findChild<QDialog *>("expressionEditDialog");
    check(editor && editor->isVisible(), "Scalar expression editor unavailable");
    const auto beforeScalar = source->sourceText();
    enter(editor, "numericExpression0", "missing_name");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    check(editor->isVisible() && source->sourceText() == beforeScalar &&
          !editor->findChild<QLabel *>("expressionError")->text().isEmpty(),
          "Rejected scalar expression mutated source or discarded the input");
    enter(editor, "numericExpression0", "L+1");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    check(measure->text() == "6" && source->sourceText().contains("L+1"), "Direct scalar edit failed");
    run("undo");
    check(source->sourceText() == beforeScalar && measure->text() == "10", "Scalar edit undo failed");

    dialog = openMath(studio, 6);
    enter(dialog, "expressionPointName", "P");
    enter(dialog, "expressionPointX", "L");
    enter(dialog, "expressionPointY", "L/2");
    insert(dialog, studio);
    check(source->sourceText().contains("P = point(L, L/2)") && measure->text() == "(5, 2.5)" &&
          panel->selectedIsPoint() && panel->pointLabelCheck->isVisible() &&
          studio.findChild<QAction *>("style")->isEnabled() &&
          objectItem(objects, "P")->text(1) == (chinese ? "表达式点" : "Expression point"),
          "Expression point is not a styled, selectable computed point");
    panel->findChild<QPushButton *>("expressionEdit")->click();
    editor = panel->findChild<QDialog *>("expressionEditDialog");
    check(editor && editor->isVisible(), "Point expression editor unavailable");
    const auto original = source->sourceText();
    enter(editor, "numericExpression0", "missing_value");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    check(editor->isVisible() && source->sourceText() == original &&
          !editor->findChild<QLabel *>("expressionError")->text().isEmpty(),
          "Invalid point expression changed accepted geometry");
    enter(editor, "numericExpression0", "2*L");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    check(measure->text() == "(10, 2.5)" && expression->text().contains("2*L"), "Direct expression point edit failed");
    run("undo");
    check(source->sourceText() == original && measure->text() == "(5, 2.5)", "Expression point edit undo failed");
    auto undefinedPoint = original;
    undefinedPoint.replace("P = point(L, L/2)", "P = point(1/0, L/2)");
    source->setPlainText(undefinedPoint);
    run("apply");
    select("P");
    check(measure->text() == (chinese ? "未定义" : "Undefined") &&
          !canvas->visibleObjectIds().contains(panel->selectedId()),
          "Undefined expression point retained stale or fabricated geometry");
    run("undo");
    check(source->sourceText() == original && measure->text() == "(5, 2.5)",
          "Undefined point undo did not restore geometry");

    QTemporaryDir folder;
    check(folder.isValid(), "Linked geometry fixture folder missing");
    const auto file = folder.filePath("linked.gtype");
    check(fileAction(studio, &Studio::saveFile, file), "Linked fixture save failed");
    QFile raw(file);
    check(raw.open(QIODevice::ReadOnly), "Linked fixture cannot be read");
    const auto doc = QJsonDocument::fromJson(raw.readAll()).object();
    raw.close();
    Session reference;
    const auto frame = request(reference, {{"op", "open"}, {"document", doc}});
    auto positions = points(frame);
    canvas->fitView();
    auto snap = canvas->snapSettings(); snap.enabled = false; canvas->setSnapSettings(snap);
    QApplication::processEvents();
    const auto pId = objectItem(objects, "P")->data(0, Qt::UserRole).toLongLong();
    check(positions.contains("P") && !positions["P"]["free"].toBool() && canvas->visibleObjectIds().contains(pId),
          "Expression point frame is missing or marked free");
    const auto p = location(*canvas, positions["P"]);
    mouse(canvas, QEvent::MouseButtonPress, p);
    mouse(canvas, QEvent::MouseMove, p + QPoint(45, 0));
    mouse(canvas, QEvent::MouseButtonRelease, p + QPoint(45, 0));
    waitIdle(studio);
    check(source->sourceText() == original, "Expression point was directly dragged");
    const auto aId = objectItem(objects, "A")->data(0, Qt::UserRole).toLongLong();
    panel->selectMany({aId, pId}, aId);
    const auto a = location(*canvas, positions["A"]);
    mouse(canvas, QEvent::MouseButtonPress, a);
    mouse(canvas, QEvent::MouseMove, a + QPoint(35, 10));
    mouse(canvas, QEvent::MouseButtonRelease, a + QPoint(35, 10));
    waitIdle(studio);
    check(source->sourceText() == original && !panel->arrangementIssue(2).isEmpty(),
          "Nonrigid group movement or alignment was allowed");

    // Lock protects the point definition, not the evaluation of its ancestors.
    select("P");
    run("lock");
    check(!panel->findChild<QPushButton *>("expressionEdit")->isEnabled(), "Locked expression can be edited");
    select("B");
    const auto b = location(*canvas, positions["B"]);
    const auto scale = canvas->worldDelta({1, 1});
    const QPointF end = QPointF(b) + QPointF(3. / scale.x(), 4. / scale.y());
    mouse(canvas, QEvent::MouseButtonPress, b);
    mouse(canvas, QEvent::MouseMove, end);
    mouse(canvas, QEvent::MouseButtonRelease, end);
    waitIdle(studio);
    select("L");
    check(std::abs(measure->text().toDouble() - 10.) < 1e-6, "Dragging free ancestor did not update geometry getter");
    select("P");
    check(measure->text() == "(10, 5)" && !panel->findChild<QPushButton *>("expressionEdit")->isEnabled(),
          "Locked expression point did not recalculate from upstream movement");
    run("undo");
    check(source->sourceText() == original && measure->text() == "(5, 2.5)", "Upstream drag undo lost evaluated point");
    run("lock"); // unlock

    run("copyObjects");
    run("pasteObjects");
    check(panel->selectedNames() == QStringList{"P_2"} && measure->text() == "(5, 2.5)" &&
          source->sourceText().contains("P_2 = point(L_2, L_2/2)"),
          "Pasted expression point moved or lost remapped dependencies");
    check(studio.findChild<QLabel *>("notice")->text().contains(chinese ? "原位粘贴" : "Pasted in place"),
          "In-place paste did not explain why the expressions stayed in place");
    const auto pastedSource = source->sourceText();
    check(pastedSource.contains("L_2 = length(s_2)") || pastedSource.contains("L_2=length(s_2)"),
          "Getter target did not follow copied source names");
    run("undo");
    check(source->sourceText() == original, "In-place paste was not one undo");
    select("A");
    const auto expectedOffset = canvas->worldDelta({24., 24.});
    run("copyObjects");
    run("pasteObjects");
    check(panel->selectedNames() == QStringList{"A_2"}, "Ordinary geometry paste failed after in-place paste");
    const auto ordinary = request(reference, {{"op", "apply"}, {"source", source->sourceText()}});
    QJsonArray copiedCoordinates;
    for (const auto &entry : ordinary["objects"].toArray()) {
        const auto row = entry.toObject();
        if (row["name"] == "A_2") copiedCoordinates = row["measure"].toArray();
    }
    check(copiedCoordinates.size() == 2 &&
          std::abs(copiedCoordinates[0].toDouble() - expectedOffset.x()) < 1e-8 &&
          std::abs(copiedCoordinates[1].toDouble() - expectedOffset.y()) < 1e-8,
          "In-place paste incremented screen offset for ordinary geometry");
    run("undo");
    check(source->sourceText() == original, "Ordinary geometry paste undo failed");
    select("P");
    check(fileAction(studio, &Studio::openFile, file) && source->sourceText() == original,
          "Linked geometry did not reopen");
    select("P");
    check(measure->text() == "(5, 2.5)", "Computed point lost position on native round-trip");

    // Named functions are definitions, not fake scalar-valued or painted objects.
    dialog = openMath(studio, 7);
    enter(dialog, "functionName", "F");
    enter(dialog, "functionExpression", "L*x");
    const auto beforeFunction = source->sourceText();
    waitNativePreview(dialog, "functionMathPreview");
    check(source->sourceText() == beforeFunction, "Named function preview mutated source");
    insert(dialog, studio);
    check(source->sourceText().contains("F = function(x, L*x)") &&
          objectItem(objects, "F")->text(1) == (chinese ? "命名函数" : "Named function") &&
          expression->text().contains("F(x) = L*x") && !measure->isVisible() &&
          !studio.findChild<QAction *>("style")->isEnabled(),
          "Named function displayed a fabricated measurement or drawing style");
    dialog = openMath(studio, 7);
    enter(dialog, "functionName", "G");
    enter(dialog, "functionExpression", "");
    auto *call = dialog->findChild<QComboBox *>("functionExpressionValue");
    const int captured = call->findData("L");
    check(captured >= 0 && call->findData("F(x)") < 0, "Named function body picker offered unsupported nested call");
    call->setCurrentIndex(captured);
    emit call->activated(captured);
    check(dialog->findChild<QLineEdit *>("functionExpression")->text() == "L", "Function capture picker did not insert value");
    const auto acceptedFunctionSource = source->sourceText();
    enter(dialog, "functionExpression", "F(x)+1");
    insert(dialog, studio);
    check(panel->hasDraft() && source->sourceText().contains("G = function(x, F(x)+1)") &&
          objects->findItems("G", Qt::MatchExactly | Qt::MatchRecursive).isEmpty(),
          "Nested named function body was accepted or its rejected draft was lost");
    run("restore");
    check(source->sourceText() == acceptedFunctionSource, "Rejected function body changed confirmed source");
    dialog = openMath(studio, 7);
    enter(dialog, "functionName", "G");
    enter(dialog, "functionExpression", "L*x+1");
    insert(dialog, studio);

    dialog = openMath(studio, 0);
    enter(dialog, "scalarName", "v");
    call = dialog->findChild<QComboBox *>("scalarExpressionValue");
    check(call->findData("G(0)") >= 0, "Scalar function call picker lacks safe argument placeholder");
    enter(dialog, "scalarExpression", "F(F(1))+G(1)");
    insert(dialog, studio);
    check(measure->text() == "31", "Nested caller function calls were not evaluated in scalar");
    dialog = openMath(studio, 6);
    enter(dialog, "expressionPointName", "Q");
    enter(dialog, "expressionPointX", "F(2)");
    enter(dialog, "expressionPointY", "G(1)");
    insert(dialog, studio);
    check(measure->text() == "(10, 6)", "Expression point did not evaluate named functions");
    dialog = openMath(studio, 2);
    enter(dialog, "plotName", "curveLink");
    auto *plotOrigin = dialog->findChild<QComboBox *>("plotCoordsOrigin");
    check(plotOrigin && plotOrigin->findData("Q") < 0 && plotOrigin->findData("A") >= 0,
          "Coordinate origin picker offered an invalid expression point");
    call = dialog->findChild<QComboBox *>("plotExpressionValue");
    check(call->findData("G(x)") >= 0, "Plot function picker did not use its local variable");
    auto *curveType = dialog->findChild<QComboBox *>("curveType");
    curveType->setCurrentIndex(curveType->findData("parametric"));
    check(call->findData("G(t)") >= 0, "Parametric function picker retained wrong local variable");
    curveType->setCurrentIndex(curveType->findData("polar"));
    check(call->findData("G(theta)") >= 0, "Polar function picker retained wrong local variable");
    curveType->setCurrentIndex(curveType->findData("plot"));
    enter(dialog, "plotName", "curveLink");
    enter(dialog, "plotExpression", "F(x)");
    insert(dialog, studio);
    check(!panel->hasDraft() && panel->selectedNames() == QStringList{"curveLink"} &&
          source->sourceText().contains("curveLink = plot(cs, F(x),") &&
          canvas->visibleObjectIds().contains(objectItem(objects, "curveLink")->data(0, Qt::UserRole).toLongLong()),
          "Named function did not plot actual curve");

    select("F");
    const auto beforeFunctionEdit = source->sourceText();
    panel->findChild<QPushButton *>("expressionEdit")->click();
    editor = panel->findChild<QDialog *>("expressionEditDialog");
    check(editor && editor->isVisible(), "Named function editor unavailable");
    enter(editor, "numericExpression0", "G(x)");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    check(editor->isVisible() && !editor->findChild<QLabel *>("expressionError")->text().isEmpty() &&
          source->sourceText() == beforeFunctionEdit, "Invalid function edit changed accepted definition");
    enter(editor, "numericExpression0", "L*x+1");
    waitNativePreview(editor, "functionEditMathPreview");
    check(source->sourceText() == beforeFunctionEdit, "Function edit preview is not read-only");
    editor->findChild<QPushButton *>("expressionApply")->click();
    waitIdle(studio);
    select("v");
    check(measure->text() == "37", "Named function edit did not refresh dependent scalar");
    select("Q");
    check(measure->text() == "(11, 6)", "Named function edit did not refresh dependent geometry");
    run("undo");
    check(measure->text() == "(10, 6)" && source->sourceText() == beforeFunctionEdit,
          "Named function edit undo lost dependency state");

    select("F");
    run("lock");
    check(!panel->findChild<QPushButton *>("expressionEdit")->isEnabled(), "Locked named function remains editable");
    run("lock");
    auto *rename = studio.findChild<QAction *>("rename");
    check(rename && rename->isEnabled(), "Function rename unavailable");
    rename->trigger();
    auto *renameDialog = panel->findChild<QInputDialog *>();
    check(renameDialog && renameDialog->isVisible(), "Function rename dialog unavailable");
    renameDialog->setTextValue("H");
    renameDialog->accept();
    waitIdle(studio);
    check(source->sourceText().contains("H = function(x, L*x)") &&
          source->sourceText().contains("G = function(x, L*x+1)") &&
          source->sourceText().contains("v = scalar(H(H(1))+G(1))") &&
          source->sourceText().contains("Q = point(H(2), G(1))") &&
          source->sourceText().contains("H(x),"),
          "Renaming named function did not preserve bound variable and call references");
    select("Q");
    const auto renamedSource = source->sourceText();
    run("copyObjects");
    run("pasteObjects");
    check(panel->selectedNames() == QStringList{"Q_2"} && measure->text() == "(10, 6)" &&
          source->sourceText().contains("Q_2 = point(H_2(2), G_2(1))") &&
          source->sourceText().contains("G_2 = function(x, L_2*x+1)") &&
          source->sourceText().contains("H_2 = function(x, L_2*x)"),
          "Copy/paste function closure lost calls or changed local variable");
    run("undo");
    check(source->sourceText() == renamedSource, "Named function paste was not one undo");

    const auto linkedFile = folder.filePath("named-functions.gtype");
    check(fileAction(studio, &Studio::saveFile, linkedFile) && fileAction(studio, &Studio::openFile, linkedFile) &&
          source->sourceText() == renamedSource, "Named function native round-trip lost definitions");
    select("v");
    check(measure->text() == "31", "Named function scalar value lost after reopen");
    select("G");
    auto *languages = studio.findChild<QPushButton *>("language")->menu();
    auto switchLanguage = [&](const QString &code) {
        for (auto *action : languages->actions()) {
            if (action->data().toString() == code) {
                action->trigger();
                waitIdle(studio);
                return;
            }
        }
        qFatal("Missing linked-geometry language action");
    };
    switchLanguage(chinese ? "en" : "zh_CN");
    check(objectItem(objects, "G")->text(1) == (chinese ? "Named function" : "命名函数") &&
          objectItem(objects, "L")->text(1) == (chinese ? "Geometry value" : "几何量") &&
          expression->text().contains("G(x) = L*x+1") && source->sourceText() == renamedSource,
          "Hot language switch altered or left stale named numerical state");
    switchLanguage(chinese ? "zh_CN" : "en");
}
}

void checkNumericalDialogs() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *source = studio.findChild<SourceEditor *>();
    auto *panel = studio.findChild<Inspector *>();
    auto *objects = panel->objects;
    auto *value = panel->findChild<QLabel *>("measure");
    auto *math = studio.findChild<QAction *>("math");
    auto selectOnly = [&](const QString &name) {
        const auto id = objectItem(objects, name)->data(0, Qt::UserRole).toLongLong();
        panel->select(id);
        check(panel->selectedNames() == QStringList{name}, "Expected exactly one numerical object selected");
    };
    auto run = [&](const char *name) {
        auto *action = studio.findChild<QAction *>(name);
        check(action && action->isEnabled(), "Numerical test command unavailable");
        action->trigger();
        waitIdle(studio);
    };
    const bool chinese = QLocale().language() == QLocale::Chinese;
    check(math->text() == (chinese ? "数学…" : "Math…"), "Math command language mismatch");

    auto *dialog = openMath(studio, 0);
    enter(dialog, "scalarName", "a");
    enter(dialog, "scalarExpression", "2+3");
    insert(dialog, studio);
    check(source->sourceText() == "a = scalar(2+3)" && objectCount(objects) == 1
              && objects->currentItem() == objectItem(objects, "a") && value->text() == "5",
          "Scalar dialog failed to create editable numeric object or display its evaluated value");
    check(objectItem(objects, "a")->text(1) == (chinese ? "标量" : "Scalar"),
          "Scalar object kind is not localized");
    check(!studio.findChild<QAction *>("style")->isEnabled(), "Non-rendering scalar exposes visual style");

    // Creating the first function from a drawing without coordinates inserts
    // its origin, coordinate system, and plot atomically in one undo step.
    dialog = openMath(studio, 2);
    enter(dialog, "plotName", "f");
    enter(dialog, "plotExpression", "a*sin(x)");
    check(dialog->findChild<QComboBox *>("plotCoordinate")->currentData().toString().isEmpty(),
          "First plot should offer a new coordinate system");
    insert(dialog, studio);
    const auto first = source->sourceText();
    check(first.contains("O = (0, 0)") && first.contains("cs = coords(O, -6, 6, -4, 4, 1, 1)")
              && first.contains("f = plot(cs, a*sin(x), -6, 6)") && objectCount(objects) == 4,
          "First plot dialog did not create one coordinate construction plus function");
    check(objects->currentItem() == objectItem(objects, "f"), "Plot not selected after insertion");
    run("undo");
    check(source->sourceText() == "a = scalar(2+3)" && objectCount(objects) == 1,
          "First plot setup was not one undo transaction");
    run("redo");
    check(source->sourceText() == first && objectCount(objects) == 4, "Plot redo lost a dependency");

    dialog = openMath(studio, 1);
    enter(dialog, "coordsName", "cs2");
    auto *origin = dialog->findChild<QComboBox *>("coordsOrigin");
    origin->setCurrentIndex(origin->findData("O"));
    number(dialog, "coordsXMin", -2.);
    number(dialog, "coordsXMax", 8.);
    number(dialog, "coordsYMin", -3.);
    number(dialog, "coordsYMax", 9.);
    number(dialog, "coordsXScale", 2.);
    number(dialog, "coordsYScale", 3.);
    insert(dialog, studio);
    check(source->sourceText().contains("cs2 = coords(O, -2, 8, -3, 9, 2, 3)")
              && objectCount(objects) == 5 && value->text().contains("[-2, 8]")
              && value->text().contains("(2, 3)"),
          "Independent coordinate system did not retain world units and ranges");

    const auto priorCoords = source->sourceText();
    dialog = openMath(studio, 1);
    enter(dialog, "coordsName", "csSci");
    auto *sciOrigin = dialog->findChild<QComboBox *>("coordsOrigin");
    sciOrigin->setCurrentIndex(sciOrigin->findData("O"));
    enter(dialog, "coordsXMin", "-1e6");
    enter(dialog, "coordsXMax", "1e6");
    enter(dialog, "coordsXScale", "1e309");
    dialog->findChild<QPushButton *>("mathInsert")->click();
    check(dialog->isVisible() && !dialog->findChild<QLabel *>("mathError")->text().isEmpty()
              && source->sourceText() == priorCoords,
          "Nonfinite scale was silently clamped or submitted");
    enter(dialog, "coordsXScale", "1e-9");
    insert(dialog, studio);
    check(source->sourceText().contains("csSci = coords(O, -1e6, 1e6, -4, 4, 1e-9, 1)"),
          "Scientific coordinate inputs were clamped, rounded or changed");
    run("undo");
    check(source->sourceText() == priorCoords, "Scientific coordinate undo lost earlier systems");

    dialog = openMath(studio, 2);
    auto *systems = dialog->findChild<QComboBox *>("plotCoordinate");
    systems->setCurrentIndex(systems->findData("cs2"));
    check(dialog->findChild<QLineEdit *>("plotDomainMin")->text() == "-2"
              && dialog->findChild<QLineEdit *>("plotDomainMax")->text() == "8",
          "Plot domain did not default to selected coordinate system's x range");
    enter(dialog, "plotName", "g");
    enter(dialog, "plotExpression", "sqrt(x)");
    enter(dialog, "plotDomainMin", "-1e0");
    enter(dialog, "plotDomainMax", "4e0");
    insert(dialog, studio);
    const auto valid = source->sourceText();
    check(valid.contains("g = plot(cs2, sqrt(x), -1e0, 4e0)") && objectCount(objects) == 6
              && objects->currentItem() == objectItem(objects, "g") && value->text() == "[-1, 4]",
          "Plot dialog did not target the independent coordinate system");
    run("locate");
    check(source->textCursor().block().text().contains("g = plot(cs2"),
          "F4 did not locate the plot source declaration");

    // Invalid input is never committed and the proposed source stays editable.
    dialog = openMath(studio, 2);
    enter(dialog, "plotName", "bad");
    enter(dialog, "plotExpression", "not_a_math_function(x)");
    insert(dialog, studio);
    check(objectCount(objects) == 6 && source->sourceText().contains("bad = plot(")
              && !math->isEnabled() && panel->hasDraft(), "Invalid plot mutated the drawing or lost its draft");
    run("restore");
    check(source->sourceText() == valid && objectCount(objects) == 6, "Rejected expression altered the committed drawing");

    dialog = openMath(studio, 0);
    enter(dialog, "scalarName", "x");
    enter(dialog, "scalarExpression", "2");
    insert(dialog, studio);
    check(objectCount(objects) == 6 && source->sourceText().contains("x = scalar(2)") && panel->hasDraft(),
          "Reserved scalar name bypassed the engine's source validation");
    run("restore");

    // Moving the named origin updates coordinate metadata without replacing the object.
    selectOnly("cs2");
    auto movedOrigin = valid;
    movedOrigin.replace("O = (0, 0)", "O = (1, 2)");
    source->setPlainText(movedOrigin);
    run("apply");
    check(panel->selectedNames() == QStringList{"cs2"}
              && panel->coordinateSystems().value("cs2")["origin"].toArray() == QJsonArray{1, 2}
              && value->text().contains("(1, 2)"), "Coordinate inspector did not refresh origin from numeric delta");
    run("undo");
    check(source->sourceText() == valid && value->text().contains("(0, 0)"),
          "Coordinate origin metadata did not follow undo");

    // Source edits preserving object structure exercise the numerical delta path.
    selectOnly("a");
    auto changed = valid;
    changed.replace("scalar(2+3)", "scalar(6*2)");
    source->setPlainText(changed);
    run("apply");
    check(value->text() == "12", "Scalar inspector failed to refresh from numeric delta");
    changed.replace("scalar(6*2)", "scalar(1/0)");
    source->setPlainText(changed);
    run("apply");
    check(value->text() == (chinese ? "未定义" : "Undefined"), "Undefined scalar was displayed as a numeric zero");
    run("undo");
    check(value->text() == "12", "Undo failed to restore earlier scalar value");

    QTemporaryDir folder;
    check(folder.isValid(), "Numerical fixture directory unavailable");
    const auto file = folder.filePath("functions.gtype");
    const auto saved = source->sourceText();
    check(fileAction(studio, &Studio::saveFile, file) && fileAction(studio, &Studio::openFile, file)
              && source->sourceText() == saved && objectCount(objects) == 6,
          "Save and reopen lost numerical objects");
    // Select actual numerical curve ink on the canvas, not only a tree row.
    QFile input(file);
    check(input.open(QIODevice::ReadOnly), "Cannot inspect saved plot fixture");
    const auto native = QJsonDocument::fromJson(input.readAll()).object();
    input.close();
    Session reference;
    const auto frame = request(reference, {{"op", "open"}, {"document", native}});
    auto *canvas = studio.findChild<Canvas *>();
    canvas->fitView();
    QApplication::processEvents();
    const auto plotId = objectItem(objects, "g")->data(0, Qt::UserRole).toLongLong();
    check(canvas->visibleObjectIds().contains(plotId), "Plot has no selectable rendered ink");
    bool picked = false;
    for (const auto &entry : frame["upsert"].toArray()) {
        const auto part = entry.toObject();
        if (part["id"].toInteger() != plotId)
            continue;
        for (const auto &stroke : part["body"].toObject()["strokes"].toArray()) {
            const auto path = stroke.toArray();
            const auto stride = std::max<qsizetype>(1, path.size() / 16);
            for (qsizetype i = path.size() / 4; i < path.size() && !picked; i += stride) {
                const auto point = path[i].toArray();
                if (point.size() != 2)
                    continue;
                const auto position = canvas->toWidget({point[0].toDouble(), point[1].toDouble()});
                if (!canvas->rect().contains(position.toPoint()))
                    continue;
                mouse(canvas, QEvent::MouseButtonPress, position);
                mouse(canvas, QEvent::MouseButtonRelease, position);
                waitIdle(studio);
                picked = panel->selectedId() == plotId;
            }
        }
    }
    check(picked, "Function plot could not be selected by clicking its curve");
    selectOnly("a");
    check(value->text() == "12", "Reopened scalar did not recover its derived value");

    // Exercise the same runtime language command, with temporary settings.
    const auto oldFormat = QSettings::defaultFormat();
    const auto oldOrganization = qApp->organizationName();
    const auto originalLanguage = QString::fromUtf8(qgetenv("GRAPHTYPE_LANGUAGE"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());
    qApp->setOrganizationName("GraphTypeNumericalDialogTest");
    auto *languages = studio.findChild<QPushButton *>("language")->menu();
    auto switchTo = [&](const QString &code) {
        for (auto *action : languages->actions()) {
            if (action->data().toString() == code) {
                action->trigger();
                waitIdle(studio);
                return;
            }
        }
        qFatal("Missing language selection");
    };
    switchTo(chinese ? "en" : "zh_CN");
    check(math->text() == (chinese ? "Math…" : "数学…")
              && objectItem(objects, "a")->text(1) == (chinese ? "Scalar" : "标量")
              && value->text() == "12" && source->sourceText() == saved,
          "Hot language switch changed numerical state or left stale text");
    switchTo(originalLanguage);

    // Slider changes are normal engine transactions, never a local value model.
    dialog = openMath(studio, 3);
    enter(dialog, "sliderName", "aSlider");
    insert(dialog, studio);
    const auto sliderSource = source->sourceText();
    check(sliderSource.contains("aSlider = slider(0.55, 0.2, 0.75, 0.005)") &&
          objectCount(objects) == 7 && panel->selectedNames() == QStringList{"aSlider"}
          && value->text() == "0.55", "Slider dialog failed to create editable parameter");
    auto *thumb = panel->findChild<QSlider *>("sliderThumb");
    auto *exact = panel->findChild<QLineEdit *>("sliderExact");
    auto *setValue = panel->findChild<QPushButton *>("sliderApply");
    check(thumb->isVisible() && thumb->isEnabled() && exact->isEnabled() &&
          !studio.findChild<QAction *>("style")->isEnabled(), "Slider exposes wrong controls");
    exact->setText("5.123e-1");
    setValue->click();
    waitIdle(studio);
    check(value->text() == "0.5123" && source->sourceText() != sliderSource,
          "Exact slider entry was clamped to step grid or not committed");
    const auto exactSource = source->sourceText();
    exact->setText("1e309");
    setValue->click();
    waitIdle(studio);
    check(source->sourceText() == exactSource && !exact->toolTip().isEmpty(),
          "Nonfinite slider entry modified the accepted drawing");
    run("undo");
    check(source->sourceText() == sliderSource && value->text() == "0.55",
          "Slider exact edit was not a normal undo transaction");

    // Create a dependent parametric curve and request a real AST/typeset preview.
    dialog = openMath(studio, 2);
    auto *curveType = dialog->findChild<QComboBox *>("curveType");
    curveType->setCurrentIndex(curveType->findData("parametric"));
    enter(dialog, "plotName", "curveC");
    enter(dialog, "plotExpression", "aSlider*cos(t)");
    enter(dialog, "curveSecondExpression", "sin(t)");
    waitNativePreview(dialog, "mathCurvePreview");
    check(source->sourceText() == sliderSource && !dialog->findChild<QPushButton *>("mathPreview"),
          "Math curve preview mutated source or retained manual button");
    insert(dialog, studio);
    check(source->sourceText().contains("curveC = parametric(") &&
          source->sourceText().contains("aSlider*cos(t), sin(t), 0, 6.283185307179586)") &&
          objectCount(objects) == 8, "Parametric creation failed");
    auto *curveText = panel->findChild<QLabel *>("curveExpression");
    check(curveText->text().contains("aSlider*cos(t)") && curveText->text().contains("sin(t)"),
          "Parametric expressions absent in properties");
    dialog = openMath(studio, 2);
    curveType = dialog->findChild<QComboBox *>("curveType");
    curveType->setCurrentIndex(curveType->findData("polar"));
    enter(dialog, "plotName", "curveR");
    waitNativePreview(dialog, "mathCurvePreview");
    check(nativePreview(dialog, "mathCurvePreview")->toolTip().contains("curveR"),
          "Polar preview retained the previous curve kind or name");
    insert(dialog, studio);
    check(source->sourceText().contains("curveR = polar(") && objectCount(objects) == 9,
          "Polar curve creation failed");

    dialog = openMath(studio, 4);
    enter(dialog, "curveLabelName", "curveL");
    auto *curveChoice = dialog->findChild<QComboBox *>("curveLabelCurve");
    curveChoice->setCurrentIndex(curveChoice->findData("curveC"));
    auto *anchorChoice = dialog->findChild<QComboBox *>("curveLabelAnchor");
    anchorChoice->setCurrentIndex(anchorChoice->findData("O"));
    insert(dialog, studio);
    check(source->sourceText().contains("curveL = curvelabel(O, curveC)") &&
          objectCount(objects) == 10 && curveText->text().contains("aSlider*cos(t)"),
          "Linked formula label missing or not referencing actual curve");
    const auto beforeEdit = source->sourceText();
    selectOnly("curveC");
    panel->findChild<QPushButton *>("curveEdit")->click();
    auto *editor = panel->findChild<QDialog *>("curveEditDialog");
    check(editor && editor->isVisible(), "Curve edit dialog did not open");
    enter(editor, "curveExpression0", "unknown_function(t)");
    editor->findChild<QPushButton *>("curveApply")->click();
    waitIdle(studio);
    check(editor->isVisible() && source->sourceText() == beforeEdit &&
          !editor->findChild<QLabel *>("curveError")->text().isEmpty(),
          "Invalid curve edit altered accepted source or lost editable input");
    enter(editor, "curveExpression0", "2*aSlider*cos(t)");
    waitNativePreview(editor, "curveMathPreview");
    check(source->sourceText() == beforeEdit, "Curve edit preview not read-only");
    editor->findChild<QPushButton *>("curveApply")->click();
    waitIdle(studio);
    check(source->sourceText().contains("2*aSlider*cos(t)") && curveText->text().contains("2*aSlider*cos(t)"),
          "Curve inspector failed to commit expression edit");
    selectOnly("curveL");
    check(curveText->text().contains("2*aSlider*cos(t)"), "Linked formula label did not follow changed expression");
    run("undo");
    check(source->sourceText() == beforeEdit && curveText->text().contains("aSlider*cos(t)") &&
          !curveText->text().contains("2*aSlider*cos(t)"), "Curve edit undo did not restore linked formula");

    // Deliver a real widget gesture, hold its release until a preview arrives.
    selectOnly("aSlider");
    const auto beforeDrag = source->sourceText();
    QApplication::processEvents();
    auto handle = [&] {
        QStyleOptionSlider option;
        option.initFrom(thumb);
        option.orientation = Qt::Horizontal;
        option.minimum = thumb->minimum();
        option.maximum = thumb->maximum();
        option.sliderPosition = thumb->sliderPosition();
        option.sliderValue = thumb->value();
        return thumb->style()->subControlRect(QStyle::CC_Slider, &option, QStyle::SC_SliderHandle, thumb).center();
    };
    int previews = 0;
    const auto watched = QObject::connect(&studio, &Studio::previewApplied, &studio, [&](double, double) { ++previews; });
    auto dragTo = [&] {
        const auto start = handle();
        mouse(thumb, QEvent::MouseButtonPress, start);
        check(thumb->isSliderDown() && panel->isSliderDragging(), "Slider thumb did not begin a gesture");
        const auto end = QPoint(thumb->width() - 15, start.y());
        mouse(thumb, QEvent::MouseMove, end);
        return end;
    };
    const auto end = dragTo();
    waitFor([&] { return previews > 0; }, "Slider drag did not deliver engine preview");
    check(source->sourceText() == beforeDrag && thumb->isEnabled() && source->isReadOnly() &&
          !exact->isEnabled(), "Slider preview changed accepted source or lost active control");
    mouse(thumb, QEvent::MouseButtonRelease, end);
    waitIdle(studio);
    check(source->sourceText() != beforeDrag && !panel->isSliderDragging(), "Slider release did not commit");
    run("undo");
    check(source->sourceText() == beforeDrag && value->text() == "0.55", "One drag did not create exactly one undo");
    previews = 0;
    dragTo();
    waitFor([&] { return previews > 0; }, "Second slider preview did not arrive");
    QKeyEvent escape(QEvent::KeyPress, Qt::Key_Escape, Qt::NoModifier);
    QApplication::sendEvent(thumb, &escape);
    waitIdle(studio);
    check(source->sourceText() == beforeDrag && !panel->isSliderDragging() &&
          value->text() == "0.55", "Escape failed to restore committed slider value");
    QObject::disconnect(watched);
    run("lock");
    check(!thumb->isEnabled() && !exact->isEnabled(), "Locked slider remains editable");
    run("lock");
    source->setPlainText(beforeDrag + "\n# draft");
    check(!thumb->isEnabled() && !exact->isEnabled(), "Dirty source did not disable slider");
    run("restore");

    const auto advanced = source->sourceText();
    const auto curvesFile = folder.filePath("advanced-curves.gtype");
    check(fileAction(studio, &Studio::saveFile, curvesFile) &&
          fileAction(studio, &Studio::openFile, curvesFile) &&
          source->sourceText() == advanced && objectCount(objects) == 10,
          "Advanced numerical drawing failed native round-trip");
    selectOnly("curveC");
    switchTo(chinese ? "en" : "zh_CN");
    check(objectItem(objects, "curveC")->text(1) == (chinese ? "Parametric curve" : "参数曲线") &&
          curveText->text().contains("aSlider*cos(t)") && source->sourceText() == advanced,
          "Runtime language switching lost parametric state");
    switchTo(originalLanguage);

    // Create, preview, edit, undo and reopen both analytic and sampled plane curves.
    dialog = openMath(studio, 2);
    curveType = dialog->findChild<QComboBox *>("curveType");
    curveType->setCurrentIndex(curveType->findData("ellipse"));
    enter(dialog, "plotName", "ell");
    enter(dialog, "planeExpression2", "aSlider+1");
    auto *coordinate = dialog->findChild<QComboBox *>("plotCoordinate");
    check(coordinate && coordinate->count() > 1, "Plane curve coordinate choices missing");
    coordinate->setCurrentIndex(1);
    waitNativePreview(dialog, "mathCurvePreview");
    insert(dialog, studio);
    check(source->sourceText().contains("ell = ellipse(") && objectCount(objects) == 11,
          "Analytic ellipse creation failed");
    selectOnly("ell");
    check(curveText->text().contains("aSlider+1"), "Ellipse inspector did not retain parameters");
    panel->findChild<QPushButton *>("curveEdit")->click();
    editor = panel->findChild<QDialog *>("curveEditDialog");
    check(editor && editor->isVisible(), "Analytic curve edit dialog missing");
    const auto ellipseSource = source->sourceText();
    enter(editor, "curveExpression2", "missingParameter");
    editor->findChild<QPushButton *>("curveApply")->click();
    waitIdle(studio);
    check(editor->isVisible() && source->sourceText() == ellipseSource, "Invalid conic edit mutated source");
    enter(editor, "curveExpression2", "2");
    waitNativePreview(editor, "curveMathPreview");
    editor->findChild<QPushButton *>("curveApply")->click();
    waitIdle(studio);
    check(source->sourceText() != ellipseSource, "Conic edit failed");
    run("undo");
    check(source->sourceText() == ellipseSource, "Conic edit did not undo");
    dialog = openMath(studio, 2);
    curveType = dialog->findChild<QComboBox *>("curveType");
    curveType->setCurrentIndex(curveType->findData("implicit"));
    enter(dialog, "plotName", "impl");
    enter(dialog, "planeExpression0", "x^2+y^2-1");
    coordinate = dialog->findChild<QComboBox *>("plotCoordinate");
    coordinate->setCurrentIndex(1);
    waitNativePreview(dialog, "mathCurvePreview");
    insert(dialog, studio);
    check(source->sourceText().contains("impl = implicit(") && objectCount(objects) == 12,
          "Implicit curve creation failed");
    selectOnly("impl");
    check(curveText->text().contains("x^2+y^2-1"), "Implicit inspector did not retain expression");
    const auto planeSource=source->sourceText();
    const auto planeFile=folder.filePath("plane-curves.gtype");
    check(fileAction(studio, &Studio::saveFile, planeFile) &&
          fileAction(studio, &Studio::openFile, planeFile) &&
          source->sourceText() == planeSource && objectCount(objects) == 12,
          "Plane curve native round-trip failed");

    checkGeometryNumericalLinks();
    checkLiveNativePreview();
    qApp->setOrganizationName(oldOrganization);
    QSettings::setDefaultFormat(oldFormat);
}


void checkRegionDialogs() {
    // Verify the actual retained compound path, not just the export bytes.
    Session engine;
    Canvas canvas(nullptr);
    canvas.resize(900,640);canvas.setAttribute(Qt::WA_DontShowOnScreen);canvas.show();
    const auto drawing=request(engine,{{"op","new"},{"source","O=(0,0)\nA=(4,0)\nB=(2,0)\nc=circle(O,A)\nd=circle(O,B)\nr=region(c,d)"}});
    check(drawing["ok"].toBool(),"Region drawing failed");
    QJsonArray edits;
    for(const QString &name:{"O","A","B","c","d"})edits.append(QJsonObject{{"op","visibility"},{"name",name},{"visible",false}});
    check(request(engine,{{"op","batch"},{"edits",edits}})["ok"].toBool(),"Cannot hide region inputs");
    const auto frame=request(engine,{{"op","inspect"}});
    check(canvas.display(frame),"Compound native region frame rejected");
    const auto id=frame["document"].toObject()["objects"].toObject()["r"].toObject()["id"].toInteger();
    const auto center=canvas.toWidget({450,320});
    const auto scale=frame["scale"].toDouble();
    QSignalSpy selected(&canvas,&Canvas::selected);
    auto click=[&](QPointF at){QTest::mouseClick(&canvas,Qt::LeftButton,Qt::NoModifier,at.toPoint());};
    click(center);
    check(!selected.isEmpty()&&selected.last()[0].toLongLong()==0,"Hole incorrectly hit as filled region");
    click(canvas.toWidget({450+3*scale,320}));
    check(selected.last()[0].toLongLong()==id,"Filled annulus did not hit");

    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen,QApplication::platformName()!="offscreen");
    studio.show();waitIdle(studio);
    auto *panel=studio.findChild<Inspector*>();
    auto *source=panel->source;
    auto run=[&](const char *name){
        auto *action=studio.findChild<QAction*>(name);
        check(action&&action->isEnabled(),"Region test command unavailable");
        action->trigger();waitIdle(studio);
    };
    source->setPlainText("O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\nA=(0,0)\nB=(4,0)\nC=(4,4)\nD=(0,4)\nE=(2,2)\nF=(6,2)\nG=(6,6)\nH=(2,6)\np=polygon(A,B,C,D)\nq=polygon(E,F,G,H)");
    run("apply");
    auto *dialog=openMath(studio,8);
    enter(dialog,"regionName","disk");
    enter(dialog,"regionExpression","x^2+y^2-1");
    auto *coord=dialog->findChild<QComboBox*>("regionCoordinate");
    coord->setCurrentIndex(coord->findData("cs"));
    insert(dialog,studio);
    check(source->sourceText().contains("disk = inequality(cs, x^2+y^2-1, le)"),"Region math creation failed");
    const auto count=objectCount(panel->objects);
    dialog=openMath(studio,8);
    enter(dialog,"regionName","cut");
    auto *op=dialog->findChild<QComboBox*>("regionOperation");
    op->setCurrentIndex(op->findData("difference"));
    dialog->findChild<QComboBox*>("regionOperand0")->setCurrentText("p");
    dialog->findChild<QComboBox*>("regionOperand1")->setCurrentText("q");
    auto *hide=dialog->findChild<QCheckBox*>("regionHideInputs");
    check(hide&&hide->isChecked()&&hide->isVisible(),"Region input visibility choice missing");
    insert(dialog,studio);
    check(source->sourceText().contains("cut = difference(p, q)")&&objectCount(panel->objects)==count+1,
          "Boolean region creation failed");
    const auto cutId=objectItem(panel->objects,"cut")->data(0,Qt::UserRole).toLongLong();
    check(panel->selectedNames()==QStringList{"cut"},"Boolean result not selected");
    QTemporaryDir folder;check(folder.isValid(),"Region fixture directory unavailable");
    const auto file=folder.filePath("regions.gtype");
    check(fileAction(studio,&Studio::saveFile,file),"Region file save failed");
    QFile saved(file);check(saved.open(QIODevice::ReadOnly),"Region document missing");
    const auto doc=QJsonDocument::fromJson(saved.readAll()).object();
    saved.close();
    check(doc["objects"].toObject()["p"].toObject()["hidden"].toBool()&&doc["objects"].toObject()["q"].toObject()["hidden"].toBool(),
          "Region creation did not honor hide-inputs option");
    auto *edit=panel->findChild<QPushButton*>("curveEdit");
    check(edit&&edit->isVisible(),"Region editor unavailable");
    edit->click();
    dialog=panel->findChild<QDialog*>("regionEditDialog");
    check(dialog&&dialog->isVisible(),"Region property dialog missing");
    const auto shot=qEnvironmentVariable("GRAPHTYPE_REGION_SCREENSHOT");
    if(!shot.isEmpty())check(dialog->grab().save(shot+"-edit.png"),"Region dialog screenshot failed");
    op=dialog->findChild<QComboBox*>("regionOperation");
    op->setCurrentIndex(op->findData("union"));
    dialog->findChild<QComboBox*>("regionOperand0")->setCurrentText("p");
    dialog->findChild<QComboBox*>("regionOperand1")->setCurrentText("q");
    dialog->findChild<QPushButton*>("regionApply")->click();
    waitIdle(studio);
    check(source->sourceText().contains("cut = union(p, q)")&&objectItem(panel->objects,"cut")->data(0,Qt::UserRole).toLongLong()==cutId,
          "Region editor failed to retain identity");
    run("undo");
    check(source->sourceText().contains("cut = difference(p, q)"),"Region undo failed");
    check(fileAction(studio,&Studio::saveFile,file)&&fileAction(studio,&Studio::openFile,file),"Region save/re-open failed");
    panel->objects->setCurrentItem(objectItem(panel->objects,"cut"));
    QApplication::processEvents();
    panel->editStyleButton->click();
    auto *style=studio.findChild<QDialog*>("styleEditor");
    check(style&&style->isVisible(),"Region style editor unavailable");
    auto *fillEnabled=style->findChild<QCheckBox*>("fillEnabled");
    check(fillEnabled&&fillEnabled->isChecked(),"Default region fill missing");
    fillEnabled->click();
    style->findChild<QPushButton*>("apply")->click();waitIdle(studio);
    check(fileAction(studio,&Studio::saveFile,file)&&fileAction(studio,&Studio::openFile,file),"Region none fill save/re-open failed");
    panel->objects->setCurrentItem(objectItem(panel->objects,"cut"));QApplication::processEvents();
    panel->editStyleButton->click();
    style=qobject_cast<QDialog*>(QApplication::activeModalWidget());
    check(style&&style->objectName()=="styleEditor"&&!style->findChild<QCheckBox*>("fillEnabled")->isChecked(),
          "Region none fill reverted to blue after reopen");
    style->findChild<QPushButton*>("cancelStyle")->click();waitIdle(studio);
    const auto svg=folder.filePath("region.svg");
    std::optional<bool> exported;
    studio.exportFile(svg,"svg",[&](bool ok){exported=ok;});
    waitFor([&]{return exported.has_value();},"Region export timeout");
    check(*exported,"Region vector export failed");
    if(!shot.isEmpty())check(studio.findChild<Canvas*>()->grab().save(shot+"-canvas.png"),"Region canvas screenshot failed");
}

void checkCurveOperationDialogs(){
    Studio studio;studio.setAttribute(Qt::WA_DontShowOnScreen,QApplication::platformName()!="offscreen");
    studio.show();waitIdle(studio);
    auto *panel=studio.findChild<Inspector*>();auto *source=panel->source;
    auto run=[&](const char *name){auto *action=studio.findChild<QAction*>(name);check(action&&action->isEnabled(),"Curve operation command unavailable");action->trigger();waitIdle(studio);};
    source->setPlainText("O=(0,0)\ncs=coords(O,-4,4,-4,4,1,1)\na=slider(1,0,2,0.25)\nf=plot(cs,x^2,-2,2)\nA=(-2,1)\nB=(2,1)\nl=segment(A,B)");
    run("apply");
    auto *dialog=openMath(studio,9);
    enter(dialog,"operationName","P");
    dialog->findChild<QComboBox*>("curveOperand0")->setCurrentText("f");
    enter(dialog,"curveParameter0","a");
    insert(dialog,studio);
    check(source->sourceText().contains("P = pointon(f, a)"),"Point-on-curve creation failed");
    dialog=openMath(studio,9);enter(dialog,"operationName","I");
    auto *op=dialog->findChild<QComboBox*>("curveOperation");
    op->setCurrentIndex(op->findData("curveintersect"));
    dialog->findChild<QComboBox*>("curveOperand0")->setCurrentText("f");
    dialog->findChild<QComboBox*>("curveOperand1")->setCurrentText("l");
    enter(dialog,"curveParameter0","0.8");enter(dialog,"curveParameter1","0.7");
    insert(dialog,studio);
    check(source->sourceText().contains("I = curveintersect(f, l, 0.8, 0.7)"),"Curve-intersection creation failed");
    const auto id=objectItem(panel->objects,"I")->data(0,Qt::UserRole).toLongLong();
    auto *edit=panel->findChild<QPushButton*>("curveEdit");
    check(edit&&edit->isVisible(),"Curve operation property editor missing");
    edit->click();dialog=panel->findChild<QDialog*>("curveOperationEdit");
    check(dialog&&dialog->isVisible(),"Curve operation edit dialog missing");
    const auto shot=qEnvironmentVariable("GRAPHTYPE_CURVE_SCREENSHOT");
    if(!shot.isEmpty())check(dialog->grab().save(shot+"-edit.png"),"Curve dialog screenshot failed");
    auto *feedback=studio.findChild<QFrame*>("feedbackBar");
    check(feedback&&!feedback->isVisible(),"Valid curve operation already has an error banner");
    const auto before=source->sourceText();
    enter(dialog,"curveParameter0","a+");
    dialog->findChild<QPushButton*>("curveOperationApply")->click();waitIdle(studio);
    check(dialog->isVisible() && dialog->isEnabled() && source->sourceText()==before,
          "Rejected curve edit changed the confirmed drawing or closed the dialog");
    check(!feedback->isVisible(),"Rejected modal curve edit leaked into current feedback");
    enter(dialog,"curveParameter0","-0.8");enter(dialog,"curveParameter1","0.3");
    dialog->findChild<QPushButton*>("curveOperationApply")->click();waitIdle(studio);
    check(!feedback->isVisible(),"Repaired curve edit left a stale error banner");
    check(source->sourceText().contains("I = curveintersect(f, l, -0.8, 0.3)")&&objectItem(panel->objects,"I")->data(0,Qt::UserRole).toLongLong()==id,"Curve operation property edit lost identity");
    dialog=openMath(studio,9);enter(dialog,"operationName","trace");
    op=dialog->findChild<QComboBox*>("curveOperation");op->setCurrentIndex(op->findData("locus"));
    dialog->findChild<QComboBox*>("curveOperand0")->setCurrentText("P");
    dialog->findChild<QComboBox*>("curveOperand1")->setCurrentText("a");
    enter(dialog,"curveParameter0","0");enter(dialog,"curveParameter1","2");
    insert(dialog,studio);
    check(source->sourceText().contains("trace = locus(P, a, 0, 2)"),"Locus creation failed");
    QTemporaryDir folder;check(folder.isValid(),"Curve test directory unavailable");
    const auto file=folder.filePath("curves.gtype");
    check(fileAction(studio,&Studio::saveFile,file)&&fileAction(studio,&Studio::openFile,file),"Curve operation save/reopen failed");
    const auto svg=folder.filePath("curves.svg");std::optional<bool> exported;
    studio.exportFile(svg,"svg",[&](bool ok){exported=ok;});waitFor([&]{return exported.has_value();},"Curve SVG export timeout");
    check(*exported,"Curve operation vector export failed");
    if(!shot.isEmpty())check(studio.findChild<Canvas*>()->grab().save(shot+"-canvas.png"),"Curve canvas screenshot failed");
}
