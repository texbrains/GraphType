#include "test_helpers.h"
#include "inspector.h"
#include "style_editor.h"

#include <QCheckBox>
#include <QAbstractItemView>
#include <QStyleOptionSpinBox>
#include <QStyleOptionComboBox>
#include <QStyleOptionSlider>
#include <QScrollBar>
#include <QSplitter>
#include <QTest>
#include <QWheelEvent>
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

void checkWorkspaceControls() {
    // Exercise the actual application style, not a duplicate mock scrollbar.
    // Keeping the thumb border inside the subcontrol preserves a large target.
    QWidget surface;
    surface.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    surface.resize(360, 260);
    QScrollBar vertical(Qt::Vertical, &surface), horizontal(Qt::Horizontal, &surface);
    vertical.setGeometry(8, 48, vertical.sizeHint().width(), 180);
    horizontal.setGeometry(40, 220, 210, horizontal.sizeHint().height());
    for (auto *bar : {&vertical, &horizontal}) {
        bar->setRange(0, 10000);
        bar->setPageStep(100);
        bar->setFocusPolicy(Qt::StrongFocus);
    }
    QPushButton primary("Apply", &surface), secondary("Cancel", &surface), ghost("Fit", &surface);
    primary.setProperty("uiRole", "primary");
    ghost.setProperty("uiRole", "ghost");
    primary.setGeometry(10, 8, 90, 32);
    secondary.setGeometry(110, 8, 90, 32);
    ghost.setGeometry(210, 8, 90, 32);
    QSplitter splitter(Qt::Horizontal, &surface);
    splitter.setHandleWidth(7);
    splitter.addWidget(new QLabel("A"));
    splitter.addWidget(new QLabel("B"));
    splitter.setGeometry(40, 56, 280, 130);
    splitter.setSizes({130, 130});
    surface.show();
    QApplication::processEvents();

    auto sliderRect = [](QScrollBar *bar) {
        QStyleOptionSlider option;
        option.initFrom(bar);
        option.orientation = bar->orientation();
        if (option.orientation == Qt::Horizontal) option.state |= QStyle::State_Horizontal;
        option.minimum = bar->minimum();
        option.maximum = bar->maximum();
        option.pageStep = bar->pageStep();
        option.sliderPosition = bar->sliderPosition();
        option.sliderValue = bar->value();
        option.upsideDown = bar->invertedAppearance();
        option.subControls = QStyle::SC_All;
        return bar->style()->subControlRect(QStyle::CC_ScrollBar, &option, QStyle::SC_ScrollBarSlider, bar);
    };
    auto drag = [&](QScrollBar *bar) {
        const bool vert = bar->orientation() == Qt::Vertical;
        const auto rect = sliderRect(bar);
        check((vert ? rect.width() : rect.height()) >= 14 &&
              (vert ? rect.height() : rect.width()) >= 28, "Scrollbar thumb has an undersized hit target");
        const QPoint from = vert ? QPoint(rect.left() + 1, rect.center().y())
                                 : QPoint(rect.center().x(), rect.top() + 1);
        const QPoint to = from + (vert ? QPoint(0, 30) : QPoint(30, 0));
        mouse(bar, QEvent::MouseButtonPress, from);
        mouse(bar, QEvent::MouseMove, to);
        mouse(bar, QEvent::MouseButtonRelease, to);
        check(bar->value() > 0, "Scrollbar drag from the thumb edge was lost");
    };
    drag(&vertical);
    drag(&horizontal);
    auto previous = vertical.value();
    QTest::keyClick(&vertical, Qt::Key_Down);
    check(vertical.value() > previous, "Scrollbar lost native keyboard scrolling");
    previous = vertical.value();
    QWheelEvent wheel(vertical.rect().center(), vertical.mapToGlobal(vertical.rect().center()), {},
                      QPoint(0, -120), Qt::NoButton, Qt::NoModifier, Qt::NoScrollPhase, false);
    QApplication::sendEvent(&vertical, &wheel);
    check(vertical.value() > previous, "Scrollbar lost native wheel scrolling");
    check(splitter.handle(1)->width() >= 7, "Splitter visual rule has an undersized hit target");

    auto sample = [](QWidget *widget, QPointF p) {
        const auto pixmap = widget->grab();
        return pixmap.toImage().pixelColor((p * pixmap.devicePixelRatio()).toPoint());
    };
    // Sample above the text: the three semantic variants are distinguishable
    // before focus, without interpreting a whole-window golden image.
    const auto emphasis = sample(&primary, {primary.width() / 2., 5.});
    const auto outline = sample(&secondary, {secondary.width() / 2., 0.});
    const auto unobtrusive = sample(&ghost, {ghost.width() / 2., 0.});
    check(emphasis.blue() > emphasis.red() + 80 && qGray(outline.rgb()) < 200 &&
          (unobtrusive.alpha() < 32 || qGray(unobtrusive.rgb()) > 225), "Primary, secondary and ghost controls have indistinct states");
    QSignalSpy clicked(&ghost, &QPushButton::clicked);
    ghost.setFocus();
    QTest::keyClick(&ghost, Qt::Key_Space);
    check(clicked.count() == 1, "Ghost control no longer supports keyboard activation");
    ghost.setEnabled(false);
    QTest::keyClick(&ghost, Qt::Key_Space);
    check(clicked.count() == 1, "Disabled ghost control can still activate");
    surface.hide();
}

bool visibleGlyph(QWidget *control, QRect target) {
    const auto image = control->grab();
    const auto pixels = image.toImage();
    const auto dpr = image.devicePixelRatio();
    // Exclude the subcontrol border: an arrow region with only a blank
    // background must fail, even when hit testing still opens the popup.
    target.adjust(4, 2, -4, -2);
    auto bounds = QRectF(target.topLeft() * dpr, QSizeF(target.size()) * dpr).toAlignedRect()
                      .intersected(pixels.rect());
    for (int y = bounds.top(); y <= bounds.bottom(); ++y)
        for (int x = bounds.left(); x <= bounds.right(); ++x)
            if (qGray(pixels.pixel(x, y)) < 190)
                return true;
    return false;
}

}

void checkStyles() {
    checkWorkspaceControls();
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
    check(up.width() >= 18 && down.width() >= 18 && visibleGlyph(width, up) && visibleGlyph(width, down),
          "The native spin arrows are invisible or too small");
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
    check(drop.width() >= 18 && visibleGlyph(dash, drop), "The native combo arrow is invisible or too small");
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
