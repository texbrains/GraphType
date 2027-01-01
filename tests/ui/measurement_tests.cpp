#include "test_helpers.h"
#include "inspector.h"
#include "style_editor.h"

#include <QComboBox>
#include <QFile>
#include <QLabel>
#include <QLocale>
#include <QPushButton>
#include <QSpinBox>
#include <QTemporaryDir>
#include <QTimer>
#include <QTreeWidget>

void checkMeasurements(Studio &studio) {
    auto *panel = studio.findChild<Inspector *>();
    auto *canvas = studio.findChild<Canvas *>();
    auto *reading = panel->findChild<QLabel *>("measure");
    const bool chinese = QLocale().language() == QLocale::Chinese;
    const auto source = panel->source->toPlainText();
    auto select = [&](const QString &name) {
        const auto rows = panel->objects->findItems(name, Qt::MatchExactly | Qt::MatchRecursive);
        check(rows.size() == 1, "Missing object in the measurements example");
        panel->objects->setCurrentItem(rows.first());
        return reading->text();
    };
    auto run = [&](const QString &name) {
        auto *action = studio.findChild<QAction *>(name);
        check(action && action->isEnabled(), "Unavailable measurement command");
        action->trigger();
        waitIdle(studio);
    };
    check(select("dist") == "5.00" && select("radius") == "2.50" && select("opening") == "90.00°"
              && select("area") == "6.00" && select("coords") == "(0.00, 3.00)",
          "Inspector values do not follow the five measurement labels");
    check(canvas->canLabel(panel->selectedId()) && !panel->addMeasurement->isVisible(),
          "A measurement label should be movable but cannot itself be measured");

    Session engine;
    const auto initial = request(engine, {{"op", "new"}, {"source", source}});
    const auto c = points(initial).value("C");
    const QPointF start(c["px"].toDouble(), c["py"].toDouble());
    const auto scale = initial["scale"].toDouble();
    const auto end = canvas->toWidget(start + QPointF(scale, 2 * scale));
    mouse(canvas, QEvent::MouseButtonPress, canvas->toWidget(start));
    mouse(canvas, QEvent::MouseMove, end);
    waitIdle(studio);
    const auto preview = canvas->grab().toImage();
    check(panel->source->toPlainText() == source, "Drag preview must keep the committed source");
    mouse(canvas, QEvent::MouseButtonRelease, end);
    waitIdle(studio);
    check(preview == canvas->grab().toImage() && select("opening") == "45.00°"
              && select("coords") == "(1.00, 1.00)" && select("area") == "2.00",
          "Moving C did not update the angle, coordinates and area in one frame");
    run("undo");
    check(select("opening") == "90.00°" && select("area") == "6.00",
          "Undo did not restore the measurements after a drag");
    QPointF position;
    for (const auto item : initial["upsert"].toArray()) {
        const auto node = item.toObject();
        if (node["label"].toObject()["name"] == "dist") {
            const auto box = node["bounds"].toArray();
            position = canvas->toWidget({(box[0].toDouble() + box[2].toDouble()) / 2,
                                         (box[1].toDouble() + box[3].toDouble()) / 2});
        }
    }
    check(!position.isNull(), "Length label missing from the canvas");
    mouse(canvas, QEvent::MouseButtonPress, position);
    mouse(canvas, QEvent::MouseMove, position + QPointF(32, -24));
    mouse(canvas, QEvent::MouseButtonRelease, position + QPointF(32, -24));
    waitIdle(studio);
    check(panel->nameOf(panel->selectedId()) == "dist" && panel->source->toPlainText() == source,
          "Dragging a measurement label changed the construction");
    run("resetLabel");
    check(!studio.isWindowModified(), "Failed to reset the measurement label position");

    auto format = [&](const QString &name, int digits, const QString &symbol, const QString &expected) {
        select(name);
        panel->editStyleButton->click();
        auto *dialog = qobject_cast<StyleEditor *>(QApplication::activeModalWidget());
        check(dialog, "Cannot edit a measurement style");
        auto *precision = dialog->findChild<QSpinBox *>("precision");
        auto *unit = dialog->findChild<QComboBox *>("unit");
        check(precision && precision->minimum() == 0 && precision->maximum() == 9
                  && precision->value() == 2 && unit && unit->findData(symbol) >= 0,
              "Missing decimal places or applicable units");
        if (symbol == "rad")
            check(unit->count() == 2 && unit->currentData() == "deg", "Incorrect angular unit choices");
        else
            check(unit->count() == 7 && unit->currentData() == "none", "Incorrect drawing unit choices");
        precision->setValue(digits);
        unit->setCurrentIndex(unit->findData(symbol));
        dialog->findChild<QPushButton *>("apply")->click();
        waitIdle(studio);
        check(reading->text() == expected && panel->source->toPlainText() == source,
              "The measurement style did not update its displayed value independently of the source");
    };
    format("area", 1, "cm", "6.0 cm²");
    format("opening", 4, "rad", "1.5708 rad");
    run("undo");
    check(reading->text() == "90.00°", "One undo should restore unit and precision together");
    run("redo");

    select("edge");
    run("lock");
    check(panel->addMeasurement->isVisible() && panel->addMeasurement->isEnabled()
              && panel->addMeasurement->text() == (chinese ? "标到图上" : "Add label"),
          "The localized measurement button must allow referencing locked geometry");
    panel->addMeasurement->click();
    waitIdle(studio);
    check(panel->nameOf(panel->selectedId()) == "m" && panel->source->toPlainText().contains("m = measure(edge)")
              && reading->text() == "5.00", "The measurement button did not add and select a label");
    run("deleteObject");
    check(panel->source->toPlainText() == source, "Deleting the extra measurement altered the example");

    QTemporaryDir folder;
    check(folder.isValid(), "Missing measurements test directory");
    const auto file = folder.filePath("measurements.gtype");
    studio.saveFile(file, [](bool ok) { check(ok, "Could not save the measurements drawing"); });
    waitIdle(studio);
    studio.openFile(file, [](bool ok) { check(ok, "Could not reopen the measurements drawing"); });
    waitIdle(studio);
    check(select("area") == "6.0 cm²" && select("opening") == "1.5708 rad",
          "Changing the object list or reopening the drawing lost measurement styles");

    QFile svg(folder.filePath("measurements.svg"));
    studio.exportFile(svg.fileName(), "svg-text", [](bool ok) { check(ok, "Could not export measurements"); });
    waitIdle(studio);
    check(svg.open(QIODevice::ReadOnly), "Cannot read the measurement export");
    const auto published = svg.readAll();
    svg.close();
    check(published.contains("6.0 cm²") && published.contains("1.5708 rad"),
          "The editable SVG must contain the displayed readings");

    panel->source->setPlainText(QString(source).replace("C = (0, 3)", "C = (2, 0)"));
    panel->apply->click();
    waitIdle(studio);
    check(select("area") == "0.0 cm²" && select("radius") == (chinese ? "未定义" : "Undefined"),
          "Collinearity must clear the radius and keep the zero area");
    QTimer guard;
    QObject::connect(&guard, &QTimer::timeout, [] { qFatal("Undefined measurements opened a publication dialog"); });
    guard.start(2000);
    run("export");
    run("print");
    guard.stop();
    const auto error = studio.findChild<QLabel *>("notice")->text();
    check(error.contains("radius") && error.contains("outer") && error.contains("opening")
              && error.contains("corner") && error.contains(chinese ? "隐藏" : "hide"),
          "The publication diagnostic must identify each failed measurement and how to resolve it");
    bool rejected = false;
    studio.exportFile(svg.fileName(), "svg-text", [&](bool ok) { rejected = !ok; });
    waitIdle(studio);
    check(rejected && svg.open(QIODevice::ReadOnly) && svg.readAll() == published,
          "Rejected measurement export must leave the previous file intact");
    svg.close();
    run("undo");
    check(select("radius") == "2.50" && select("area") == "6.0 cm²" && !studio.isWindowModified(),
          "Undo did not restore the radius and area");
}
