#include "test_helpers.h"
#include "inspector.h"
#include "style_editor.h"

#include <QCheckBox>
#include <QAbstractItemView>
#include <QStyleOptionSpinBox>
#include <QStyleOptionComboBox>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QSignalSpy>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTreeWidget>

namespace {
template<class T>
T *field(StyleEditor *dialog, const QString &name) {
    auto *control = dialog->findChild<T *>(name);
    check(control && control->isVisible(), "Missing style control");
    return control;
}
}

void checkStyles() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen);
    studio.show();
    waitIdle(studio);
    auto *canvas = studio.findChild<Canvas *>();
    auto *panel = studio.findChild<Inspector *>();
    auto *measure = panel->findChild<QLabel *>("measure");
    auto *style = studio.findChild<QAction *>("style");
    const QString source = "A=(0,0)\nB=(4,0)\nP=(1,2)\nc=circle(A,B)\nv=arrow(A,B)\n"
                           "u=line(A,B)\nH=foot(P,u)\nI=intersect(u,c)\nr=rightangle(A,H,P)\n"
                           "m=ticks(v,2)\nf=formula(P,\"x\")\nn=text(B,\"Note\",auto,left,0,21)";
    panel->source->setPlainText(source);
    panel->apply->click();
    waitIdle(studio);
    panel->findChild<QTabWidget *>()->setCurrentIndex(0);
    auto select = [&](const QString &name) {
        const auto rows = panel->objects->findItems(name, Qt::MatchExactly | Qt::MatchRecursive);
        check(rows.size() == 1 && !rows.first()->text(1).isEmpty(), "Missing object or type in inspector");
        panel->objects->setCurrentItem(rows.first());
        QApplication::processEvents();
    };
    auto run = [&](const QString &name) {
        auto *action = studio.findChild<QAction *>(name);
        check(action && action->isEnabled(), "Unavailable style test command");
        action->trigger();
        waitIdle(studio);
    };
    auto open = [&] {
        check(style && style->isEnabled() && panel->editStyleButton->isEnabled(), "Style editor disabled");
        panel->editStyleButton->click();
        auto *dialog = qobject_cast<StyleEditor *>(QApplication::activeModalWidget());
        check(dialog && dialog->isVisible(), "Style editor did not open");
        return dialog;
    };
    auto finish = [&](StyleEditor *dialog, const QString &name = "apply") {
        auto *button = field<QPushButton>(dialog, name);
        check(button->isEnabled(), "Style dialog action is unavailable");
        button->click();
        waitIdle(studio);
    };

    select("H");
    check(panel->pointLabelCheck->isVisible() && measure->text() == "(1, 0)", "Wrong foot properties");
    select("I");
    check(panel->pointLabelCheck->isVisible(), "Cannot control the intersection label");
    select("u");
    check(!panel->pointLabelCheck->isVisible() && measure->text() == "0°", "Wrong line direction");
    select("r");
    check(measure->text() == "90°", "Missing right angle measurement");
    select("m");
    check(measure->text() == "4", "Tick marks must show the length of the marked segment");

    QSignalSpy edits(panel, &Inspector::editRequested);
    select("c");
    const auto before = canvas->grab().toImage();
    auto *dialog = open();
    field<QDoubleSpinBox>(dialog, "width")->setValue(6);
    finish(dialog, "cancelStyle");
    check(edits.isEmpty() && canvas->grab().toImage() == before, "Cancel changed the drawing");
    dialog = open();
    auto *width = field<QDoubleSpinBox>(dialog, "width");
    const auto originalWidth = width->value();
    // Exercise Qt's actual native spin/drop-down subcontrols, not just value setters.
    QStyleOptionSpinBox spin;
    spin.initFrom(width);
    spin.rect = width->rect();
    spin.buttonSymbols = width->buttonSymbols();
    spin.stepEnabled = QAbstractSpinBox::StepUpEnabled | QAbstractSpinBox::StepDownEnabled;
    auto clickPart = [](QWidget *widget, const QRect &part) {
        check(!part.isEmpty(), "Native control has no clickable subcontrol");
        mouse(widget, QEvent::MouseButtonPress, part.center());
        mouse(widget, QEvent::MouseButtonRelease, part.center());
    };
    const auto up = width->style()->subControlRect(QStyle::CC_SpinBox, &spin, QStyle::SC_SpinBoxUp, width);
    const auto down = width->style()->subControlRect(QStyle::CC_SpinBox, &spin, QStyle::SC_SpinBoxDown, width);
    clickPart(width, up);
    check(width->value() > originalWidth, "Native increment arrow does not respond");
    clickPart(width, down);
    check(width->value() == originalWidth, "Native decrement arrow does not respond");
    width->setDisabled(true);
    clickPart(width, up);
    check(width->value() == originalWidth, "Disabled spin control still changes values");
    width->setEnabled(true);
    width->setValue(5.25);
    auto *dash = field<QComboBox>(dialog, "dash");
    QStyleOptionComboBox combo;
    combo.initFrom(dash);
    combo.rect = dash->rect();
    const auto drop = dash->style()->subControlRect(QStyle::CC_ComboBox, &combo, QStyle::SC_ComboBoxArrow, dash);
    clickPart(dash, drop);
    QApplication::processEvents();
    check(dash->view()->isVisible(), "Native combo arrow does not open its choices");
    dash->hidePopup();
    dash->setCurrentIndex(dash->findData("dashed"));
    field<QDoubleSpinBox>(dialog, "opacity")->setValue(65);
    field<QDoubleSpinBox>(dialog, "strokeOpacity")->setValue(40);
    field<QCheckBox>(dialog, "fillEnabled")->click();
    field<QDoubleSpinBox>(dialog, "fillOpacity")->setValue(25);
    auto *fill = field<QLineEdit>(dialog, "fill");
    fill->clear();
    check(!field<QPushButton>(dialog, "apply")->isEnabled(), "An incomplete fill color was accepted");
    fill->setText("#aabbcc");
    finish(dialog);
    const QJsonObject expected{{"op", "style"}, {"name", "c"}, {"width", 5.25}, {"dash", "dashed"},
                               {"opacity", 0.65}, {"strokeOpacity", 0.4}, {"fillOpacity", 0.25}, {"fill", "#aabbcc"}};
    const auto painted = canvas->grab().toImage();
    check(edits.size() == 1 && edits.first().first().toJsonObject() == expected && painted != before,
          "Apply should update the circle with one edit of just the changed fields");
    run("undo");
    check(canvas->grab().toImage() == before, "One undo did not restore the circle");
    run("redo");
    check(canvas->grab().toImage() == painted, "Redo did not restore the circle style");
    run("lock");
    check(!style->isEnabled() && !panel->editStyleButton->isEnabled(), "Locked object allows styling");
    run("lock");
    select("v");
    dialog = open();
    auto *arrow = field<QComboBox>(dialog, "arrow");
    arrow->setCurrentIndex(arrow->findData("both"));
    finish(dialog);
    for (auto id : {"H", "f", "n"}) {
        select(id);
        dialog = open();
        auto *font = field<QDoubleSpinBox>(dialog, "fontSize");
        check(font->value() == (QString(id) == "n" ? 21 : 32), "Style editor ignored declared font size");
        font->setValue(27);
        if (QString(id) == "H") {
            auto *radius = field<QDoubleSpinBox>(dialog, "pointRadius");
            check(radius->value() == 7.5, "Wrong default point radius");
            radius->setValue(2.5);
        }
        finish(dialog);
    }
    check(panel->source->toPlainText() == source, "Styling rewrote the source");

    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create style test folder");
    const auto file = folder.filePath("styles.gtype");
    studio.saveFile(file, [](bool ok) { check(ok, "Cannot save styles"); });
    waitIdle(studio);
    studio.openFile(file, [](bool ok) { check(ok, "Cannot reopen styles"); });
    waitIdle(studio);
    select("v");
    dialog = open();
    check(field<QComboBox>(dialog, "arrow")->currentData() == "both", "Arrowheads lost on reopen");
    finish(dialog, "cancelStyle");
    select("n");
    dialog = open();
    check(field<QDoubleSpinBox>(dialog, "fontSize")->value() == 27, "Text size lost on reopen");
    finish(dialog, "resetStyle");
    dialog = open();
    check(field<QDoubleSpinBox>(dialog, "fontSize")->value() == 21, "Reset ignored the source size");
    finish(dialog, "cancelStyle");
    select("c");
    dialog = open();
    check(field<QLineEdit>(dialog, "fill")->text() == "#aabbcc"
              && field<QDoubleSpinBox>(dialog, "width")->value() == 5.25
              && field<QDoubleSpinBox>(dialog, "opacity")->value() == 65
              && field<QDoubleSpinBox>(dialog, "strokeOpacity")->value() == 40
              && field<QDoubleSpinBox>(dialog, "fillOpacity")->value() == 25
              && field<QComboBox>(dialog, "dash")->currentData() == "dashed", "Lost circle styles");
    field<QCheckBox>(dialog, "fillEnabled")->click();
    finish(dialog);
    check(edits.last().first().toJsonObject() == QJsonObject{{"op", "style"}, {"name", "c"}, {"fill", "none"}},
          "Clearing the fill should preserve the stroke and opacity");
    run("visibility");
    finish(open(), "resetStyle");
    dialog = open();
    check(!panel->visibleCheck->isChecked() && field<QDoubleSpinBox>(dialog, "width")->value() == originalWidth
              && field<QDoubleSpinBox>(dialog, "opacity")->value() == 100
              && field<QDoubleSpinBox>(dialog, "strokeOpacity")->value() == 100
              && field<QDoubleSpinBox>(dialog, "fillOpacity")->value() == 100,
          "Reset should restore the original style without showing a hidden circle");
    finish(dialog, "cancelStyle");
}
