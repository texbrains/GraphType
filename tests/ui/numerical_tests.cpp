#include "test_helpers.h"
#include "editor/source_editor.h"
#include "inspector.h"

#include <QAction>
#include <QComboBox>
#include <QDialog>
#include <QFile>
#include <QJsonDocument>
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
#include <QTextBlock>
#include <algorithm>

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
    auto *mathPreview = dialog->findChild<QLabel *>("mathCurvePreview");
    dialog->findChild<QPushButton *>("mathPreview")->click();
    waitIdle(studio);
    check(!mathPreview->pixmap().isNull() && !mathPreview->toolTip().isEmpty() &&
          source->sourceText() == sliderSource, "Math curve preview not typeset or mutated source");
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
    editor->findChild<QPushButton *>("curvePreview")->click();
    waitIdle(studio);
    check(!editor->findChild<QLabel *>("curveMathPreview")->pixmap().isNull() &&
          source->sourceText() == beforeEdit, "Curve edit preview not read-only");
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
    qApp->setOrganizationName(oldOrganization);
    QSettings::setDefaultFormat(oldFormat);
}
