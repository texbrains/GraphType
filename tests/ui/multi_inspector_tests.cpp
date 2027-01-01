#include "test_helpers.h"
#include "inspector.h"
#include "style_editor.h"

#include <QCheckBox>
#include <QDoubleSpinBox>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSignalSpy>
#include <QTest>
#include <QTreeWidget>

namespace {
QJsonObject pointRow(int id, const QString &name, const QString &color, bool hidden = false,
                     bool locked = false) {
    return {{"id", id}, {"name", name}, {"kind", "point"}, {"line", id},
            {"color", color}, {"hidden", hidden}, {"locked", locked}, {"quantity", "coordinates"},
            {"defaultWidth", 2.}, {"defaultPointRadius", 7.5}, {"defaultFontSize", 32.},
            {"measure", QJsonArray{id, 0}}};
}

QJsonArray batchPayload(QSignalSpy &edits) {
    check(edits.size() == 1, "A multi-object operation should dispatch once");
    const auto command = edits.takeFirst().at(0).toJsonObject();
    check(command["op"].toString() == "batch" && command["edits"].isArray(),
          "Multi-object operations must be a single engine batch");
    return command["edits"].toArray();
}
}

void checkMultiInspector() {
    Inspector panel;
    panel.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    panel.resize(390, 720);
    panel.show();
    panel.activateWindow();
    auto *tree = panel.objects;
    auto *search = panel.findChild<QLineEdit *>("objectSearch");
    QJsonObject a = pointRow(1, "A", "#aa2233");
    QJsonObject b = pointRow(2, "B", "#3333aa", true, true);
    QJsonObject c = pointRow(3, "C", "#252d41");
    const QJsonObject circle{{"id", 4}, {"name", "ring"}, {"kind", "circle"}, {"line", 4},
                             {"inputs", QJsonArray{1, 2}}, {"color", "#ddccaa"}, {"defaultWidth", 2.8},
                             {"quantity", "radius"}, {"measure", 4.}, {"opacity", 0.8}};
    panel.source->setPlainText("A=(1,0)\nB=(2,0)\nC=(3,0)\nring=circle(A,B)");
    auto rebuild = [&](bool newDocument) {
        panel.updateScene({{"objects", QJsonArray{a, b, c, circle}}}, newDocument);
        QApplication::processEvents();
    };
    rebuild(true);
    QSignalSpy edits(&panel, &Inspector::editRequested);
    QSignalSpy selection(&panel, &Inspector::selectionSetChanged);

    auto clickRow = [&](const QString &name, Qt::KeyboardModifiers modifiers = Qt::NoModifier) {
        auto *item = objectItem(tree, name);
        tree->scrollToItem(item);
        QApplication::processEvents();
        QTest::mouseClick(tree->viewport(), Qt::LeftButton, modifiers, tree->visualItemRect(item).center());
        QApplication::processEvents();
    };
    panel.select(1);
    clickRow("B", Qt::ControlModifier);
    check(panel.selectedIds() == QList<qint64>{1, 2} && panel.selectedId() == 2 &&
              panel.selectedNames() == QStringList{"A", "B"},
          "Ctrl-click must add a row and make it primary");
    clickRow("B", Qt::ControlModifier);
    check(panel.selectedIds() == QList<qint64>{1} && panel.selectedId() == 1,
          "Ctrl-click must remove a row and retain a valid primary");
    panel.select(1);
    clickRow("ring", Qt::ShiftModifier);
    check(panel.selectedIds() == QList<qint64>{1, 2, 3, 4} && panel.selectedId() == 4,
          "Shift-click must select across object groups in visible order");
    check(!selection.isEmpty(), "Tree selection changes were not published to the canvas");

    panel.selectMany({1, 2}, 2);
    check(panel.visibleCheck->checkState() == Qt::PartiallyChecked &&
              panel.lockedCheck->checkState() == Qt::PartiallyChecked && panel.selectedIsPoint() &&
              panel.source->extraSelections().first().cursor.blockNumber() == 1,
          "Mixed visibility/lock or primary source highlight is wrong");
    panel.visibleCheck->click();
    auto batch = batchPayload(edits);
    check(batch.size() == 1 && batch[0].toObject()["name"] == "B" &&
              batch[0].toObject()["visible"].toBool(),
          "Mixed visibility must explicitly show all, updating only objects that differ");
    panel.lockedCheck->click();
    batch = batchPayload(edits);
    check(batch.size() == 1 && batch[0].toObject()["name"] == "A" &&
              batch[0].toObject()["locked"].toBool(),
          "Mixed lock must explicitly lock all, updating only objects that differ");

    // The selected set remains meaningful even when rows are filtered or folded.
    search->setText("ring");
    check(objectItem(tree, "A")->isHidden() && panel.selectedIds() == QList<qint64>{1, 2},
          "Filtering silently lost a selected object");
    rebuild(false);
    check(panel.selectedIds() == QList<qint64>{1, 2} && panel.selectedId() == 2 && search->text() == "ring",
          "A full scene reply silently cleared hidden selection or search");
    panel.selectMany({1, 2}, 2);
    check(search->text().isEmpty() && objectItem(tree, "A")->parent()->isExpanded(),
          "Canvas-style selection should reveal filtered rows");
    objectItem(tree, "A")->parent()->setExpanded(false);
    rebuild(false);
    check(panel.selectedIds() == QList<qint64>{1, 2} && !objectItem(tree, "A")->parent()->isExpanded(),
          "Scene rebuild expanded the explicitly folded selected group");
    panel.selectMany({1, 2, 4}, 4);
    check(panel.selectedIds() == QList<qint64>{1, 2, 4} && !objectItem(tree, "A")->parent()->isExpanded() &&
              objectItem(tree, "ring")->parent()->isExpanded(),
          "Adding a canvas selection unfolded an unrelated already selected group");

    // Simulate a successful unlock/show reply. Every command below uses the
    // same confirmed objects as an actual Inspector session update.
    b["hidden"] = false;
    b["locked"] = false;
    rebuild(false);
    panel.selectMany({1, 4}, 4);
    check(!panel.selectedIsPoint() && !panel.selectedCanMeasure(),
          "Mixed kinds must not offer single-object or point-specific edits");
    panel.editStyle();
    auto *dialog = panel.findChild<StyleEditor *>();
    check(dialog && dialog->isVisible(), "Mixed-kind batch style dialog did not open");
    auto *opacity = dialog->findChild<QDoubleSpinBox *>("opacity");
    auto *width = dialog->findChild<QDoubleSpinBox *>("width");
    auto *fillOpacity = dialog->findChild<QDoubleSpinBox *>("fillOpacity");
    auto *apply = dialog->findChild<QPushButton *>("apply");
    check(opacity && opacity->isVisible() && width && !width->isVisible() &&
              fillOpacity && !fillOpacity->isVisible() && apply && !apply->isEnabled(),
          "Batch style displayed unsupported fields or enabled an untouched edit");
    opacity->setValue(55.);
    check(apply->isEnabled(), "An explicitly changed common style field was not applicable");
    apply->click();
    batch = batchPayload(edits);
    check(batch.size() == 2, "Batch style failed to include both selected objects");
    for (const auto entry : batch) {
        const auto style = entry.toObject();
        check(style.size() == 3 && style["op"] == "style" && style["opacity"].toDouble() == 0.55,
              "Batch style wrote an untouched or unsupported field");
    }
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);

    panel.selectMany({1, 2}, 1);
    panel.editStyle();
    dialog = panel.findChild<StyleEditor *>();
    auto *mixedColor = dialog ? dialog->findChild<QCheckBox *>("mixed_color") : nullptr;
    apply = dialog ? dialog->findChild<QPushButton *>("apply") : nullptr;
    check(mixedColor && mixedColor->isVisible() && !mixedColor->isChecked() && apply && !apply->isEnabled(),
          "Mixed values require an explicit decision before applying");
    mixedColor->click();
    check(apply->isEnabled(), "Cannot apply the primary's unchanged value to a mixed field");
    apply->click();
    batch = batchPayload(edits);
    check(batch.size() == 2, "Mixed style did not update the complete selected set");
    for (const auto entry : batch) {
        const auto style = entry.toObject();
        check(style.size() == 3 && style["color"] == "#aa2233",
              "Applying a mixed color accidentally changed another property");
    }
    panel.selectMany({}, 0);
    check(panel.selectedIds().isEmpty() && !panel.selectedId() && edits.isEmpty(),
          "Clearing selection should not edit the document");
}
