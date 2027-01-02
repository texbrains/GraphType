#pragma once

#include <QAbstractSpinBox>
#include <QApplication>
#include <QColor>
#include <QFont>
#include <QIcon>
#include <QPalette>
#include <QPainter>
#include <QPainterPath>
#include <QProxyStyle>
#include <QStyleOption>
#include <QStyleFactory>
#include <QStyleHints>

// Fusion still supplies the native arrow primitives and owns all widget event
// handling. Only the frame and subcontrol metrics change. QSS-painted arrow
// buttons otherwise disappear on some Qt platforms without image resources.
class WorkspaceStyle final : public QProxyStyle {
public:
    WorkspaceStyle() : QProxyStyle(QStyleFactory::create("Fusion")) {}

    QSize sizeFromContents(ContentsType type, const QStyleOption *option, const QSize &size,
                           const QWidget *widget = nullptr) const override {
        auto result = QProxyStyle::sizeFromContents(type, option, size, widget);
        if (type == CT_ComboBox || type == CT_SpinBox) {
            result.setHeight(qMax(result.height(), 28));
            // Additional space compared with Fusion's compact stepper/dropdown.
            result.rwidth() += 8;
        }
        return result;
    }

    QRect subControlRect(ComplexControl control, const QStyleOptionComplex *option, SubControl sc,
                         const QWidget *widget = nullptr) const override {
        const auto inner = option->rect.adjusted(1, 1, -1, -1);
        const int buttonWidth = qMin(20, qMax(0, inner.width()));
        const auto right = inner.right() - buttonWidth + 1;
        auto visual = [&](QRect rect) { return visualRect(option->direction, option->rect, rect); };
        if (control == CC_ComboBox && qstyleoption_cast<const QStyleOptionComboBox *>(option)) {
            if (sc == SC_ComboBoxFrame) return option->rect;
            if (sc == SC_ComboBoxArrow) return visual(QRect(right, inner.y(), buttonWidth, inner.height()));
            if (sc == SC_ComboBoxEditField)
                return visual(inner.adjusted(6, 0, -buttonWidth - 4, 0));
        }
        if (control == CC_SpinBox) {
            if (const auto *spin = qstyleoption_cast<const QStyleOptionSpinBox *>(option)) {
                const bool stepper = spin->buttonSymbols != QAbstractSpinBox::NoButtons;
                const int middle = inner.top() + (inner.height() + 1) / 2;
                if (sc == SC_SpinBoxFrame) return option->rect;
                if (sc == SC_SpinBoxEditField)
                    return visual(inner.adjusted(6, 0, -4 - (stepper ? buttonWidth : 0), 0));
                if (sc == SC_SpinBoxUp) return stepper
                    ? visual(QRect(right, inner.y(), buttonWidth, middle - inner.top())) : QRect();
                if (sc == SC_SpinBoxDown) return stepper
                    ? visual(QRect(right, middle, buttonWidth, inner.bottom() - middle + 1)) : QRect();
            }
        }
        return QProxyStyle::subControlRect(control, option, sc, widget);
    }

    SubControl hitTestComplexControl(ComplexControl control, const QStyleOptionComplex *option,
                                     const QPoint &point, const QWidget *widget = nullptr) const override {
        if (control == CC_ComboBox || control == CC_SpinBox) {
            const QList<SubControl> parts = control == CC_ComboBox
                ? QList<SubControl>{SC_ComboBoxArrow, SC_ComboBoxEditField, SC_ComboBoxFrame}
                : QList<SubControl>{SC_SpinBoxUp, SC_SpinBoxDown, SC_SpinBoxEditField, SC_SpinBoxFrame};
            for (auto part : parts)
                if ((option->subControls & part) && subControlRect(control, option, part, widget).contains(point))
                    return part;
            return SC_None;
        }
        return QProxyStyle::hitTestComplexControl(control, option, point, widget);
    }

    void drawComplexControl(ComplexControl control, const QStyleOptionComplex *option, QPainter *painter,
                            const QWidget *widget = nullptr) const override {
        const auto *combo = control == CC_ComboBox ? qstyleoption_cast<const QStyleOptionComboBox *>(option) : nullptr;
        const auto *spin = control == CC_SpinBox ? qstyleoption_cast<const QStyleOptionSpinBox *>(option) : nullptr;
        if (!combo && !spin) {
            QProxyStyle::drawComplexControl(control, option, painter, widget);
            return;
        }
        const bool enabled = option->state & State_Enabled;
        const bool focus = option->state & State_HasFocus;
        const bool hover = option->state & State_MouseOver;
        const bool readOnly = widget && widget->property("readOnly").toBool();
        const QColor background(!enabled || readOnly ? "#f5f6f8" : "#ffffff");
        const QColor border(!enabled ? "#dce0e7" : focus ? "#3265ed" : hover ? "#626978" : "#8993a7");
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        const QRectF frame = QRectF(option->rect).adjusted(.5, .5, -.5, -.5);
        QPainterPath clip;
        clip.addRoundedRect(frame, 4.5, 4.5);
        painter->fillPath(clip, background);
        painter->setClipPath(clip, Qt::IntersectClip);
        auto drawButton = [&](SubControl part, PrimitiveElement arrow, bool stepEnabled = true) {
            if (!(option->subControls & part)) return;
            const QRect rect = subControlRect(control, option, part, widget);
            if (rect.isEmpty()) return;
            const bool available = enabled && stepEnabled && !readOnly;
            const bool active = option->activeSubControls & part;
            const bool pressed = available && active && (option->state & State_Sunken);
            const bool hot = available && active && hover;
            painter->fillRect(rect, QColor(pressed ? "#dce7ff" : hot ? "#e7ebf3" : "#f5f6f8"));
            painter->setPen(QColor("#e4e6eb"));
            const int x = option->direction == Qt::RightToLeft ? rect.right() : rect.left();
            painter->drawLine(x, rect.top(), x, rect.bottom());
            if (part == SC_SpinBoxDown)
                painter->drawLine(rect.left(), rect.top(), rect.right(), rect.top());
            QStyleOption glyph;
            glyph.direction = option->direction;
            glyph.palette = option->palette;
            glyph.palette.setColor(QPalette::ButtonText, QColor(available ? "#343947" : "#858b98"));
            glyph.palette.setColor(QPalette::WindowText, QColor(available ? "#343947" : "#858b98"));
            glyph.state = available ? State_Enabled : State_None;
            glyph.rect = QRect(QPoint(), QSize(9, 9));
            glyph.rect.moveCenter(rect.center());
            // Draw the platform style's arrow/plus/minus, not a replacement SVG.
            QProxyStyle::drawPrimitive(arrow, &glyph, painter, widget);
        };
        if (combo) {
            drawButton(SC_ComboBoxArrow, PE_IndicatorArrowDown);
        } else if (spin->buttonSymbols != QAbstractSpinBox::NoButtons) {
            const bool plusMinus = spin->buttonSymbols == QAbstractSpinBox::PlusMinus;
            drawButton(SC_SpinBoxUp, plusMinus ? PE_IndicatorSpinPlus : PE_IndicatorArrowUp,
                       spin->stepEnabled & QAbstractSpinBox::StepUpEnabled);
            drawButton(SC_SpinBoxDown, plusMinus ? PE_IndicatorSpinMinus : PE_IndicatorArrowDown,
                       spin->stepEnabled & QAbstractSpinBox::StepDownEnabled);
        }
        // Repaint the single outline last so the control keeps rounded corners.
        painter->restore();
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setPen(border);
        painter->setBrush(Qt::NoBrush);
        painter->drawPath(clip);
        painter->restore();
    }
};


inline void configureApplication(QApplication &app) {
    app.setApplicationName("GraphType");
    app.setWindowIcon(QIcon(":/texbrains.svg"));
    app.styleHints()->setColorScheme(Qt::ColorScheme::Light);
    app.setStyle(new WorkspaceStyle);
    auto font = app.font();
    font.setFamilies({font.family(), "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC"});
    font.setHintingPreference(QFont::PreferNoHinting);
    app.setFont(font);

    // Workspace colors never become the colors of a drawing or its exports.
    // Palette roles also cover native (non-stylesheet) indicators and arrows.
    auto palette = app.palette();
    palette.setColor(QPalette::Window, QColor("#ffffff"));
    palette.setColor(QPalette::Base, QColor("#ffffff"));
    palette.setColor(QPalette::AlternateBase, QColor("#f5f6f8"));
    palette.setColor(QPalette::Button, QColor("#ffffff"));
    palette.setColor(QPalette::Text, QColor("#232631"));
    palette.setColor(QPalette::WindowText, QColor("#232631"));
    palette.setColor(QPalette::ButtonText, QColor("#343947"));
    palette.setColor(QPalette::PlaceholderText, QColor("#626978"));
    palette.setColor(QPalette::Highlight, QColor("#3265ed"));
    palette.setColor(QPalette::HighlightedText, QColor("#ffffff"));
    palette.setColor(QPalette::Disabled, QPalette::Text, QColor("#858b98"));
    palette.setColor(QPalette::Disabled, QPalette::WindowText, QColor("#858b98"));
    palette.setColor(QPalette::Disabled, QPalette::ButtonText, QColor("#858b98"));
    app.setPalette(palette);

    // Buttons are secondary by default. A functional form control has a visible
    // boundary, while tool buttons/icon buttons are unobtrusive until hovered.
    // Assign uiRole=primary/ghost at the construction site, not by focus.
    app.setStyleSheet(R"(
        QWidget { color: #232631; font-size: 14px; }
        QWidget:disabled { color: #858b98; }
        QDialog { background: #fff; }
        QToolTip { background: #262d40; color: #fff; border: 0; padding: 6px 8px; font-size: 13px; }
        QDialog#shortcutGuide, QScrollArea#shortcutScroll, QWidget#shortcutColumns, QWidget#shortcutSection { background: white; }
        QLabel#shortcutHeading { font-weight: 600; color: #2454ce; padding: 2px 0; }
        QLabel#keycap { background: #f1f4fa; color: #353f56; border-radius: 4px; padding: 1px 6px; }
        QWidget#studio, QWidget#header, QWidget#footer, QWidget#tools, Inspector { background: #fff; }
        QWidget#header, QWidget#properties { border-bottom: 1px solid #e4e6eb; }
        QWidget#footer { border-top: 1px solid #e4e6eb; }
        QWidget#tools { border-right: 1px solid #e4e6eb; }
        QFrame#separator { background: #e4e6eb; }

        /* Seven logical pixels are draggable, but only one is a visible rule. */
        QSplitter::handle:horizontal {
            background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                stop:0 #fff, stop:0.42 #fff, stop:0.43 #e1e4ea,
                stop:0.57 #e1e4ea, stop:0.58 #fff, stop:1 #fff);
        }
        QSplitter::handle:vertical {
            background: qlineargradient(x1:0, y1:0, x2:0, y2:1,
                stop:0 #fff, stop:0.42 #fff, stop:0.43 #e1e4ea,
                stop:0.57 #e1e4ea, stop:0.58 #fff, stop:1 #fff);
        }
        QSplitter::handle:hover, QSplitter::handle:pressed { background: #3265ed; }
        QLabel#title { font-weight: 600; }
        QLabel#notice, QLabel#summary, QLabel#kind, QLabel#key { font-size: 13px; color: #626978; }
        QLabel#objectName { font-size: 19px; font-weight: 600; }
        QWidget#properties QCheckBox { font-size: 13px; spacing: 5px; }
        QWidget#properties QCheckBox:disabled { color: #858b98; }
        QLabel#measure { font-weight: 500; }
        QLabel#empty { padding: 18px; color: #626978; }

        QPushButton, QToolButton {
            color: #343947; background: #fff;
            border: 1px solid #8993a7; border-radius: 5px;
            min-height: 18px; padding: 4px 10px;
        }
        QPushButton:hover, QToolButton:hover { background: #f1f3f7; }
        QPushButton:pressed, QToolButton:pressed { background: #e7ebf3; }
        QPushButton:focus, QToolButton:focus { border-color: #3265ed; }
        QPushButton:disabled, QToolButton:disabled {
            background: #f5f6f8; border-color: #dce0e7; color: #858b98;
        }

        /* Ghost controls have a real (transparent) border so focus never
           moves the contents or changes the tool geometry. */
        QToolButton, QPushButton[uiRole="ghost"], QPushButton[iconOnly="true"] {
            background: transparent; border-color: transparent;
        }
        QToolButton:hover, QPushButton[uiRole="ghost"]:hover, QPushButton[iconOnly="true"]:hover {
            background: #f1f3f7;
        }
        QToolButton:pressed, QPushButton[uiRole="ghost"]:pressed, QPushButton[iconOnly="true"]:pressed {
            background: #e7ebf3;
        }
        QToolButton:focus, QPushButton[uiRole="ghost"]:focus, QPushButton[iconOnly="true"]:focus {
            border-color: #3265ed;
        }
        QToolButton:disabled, QPushButton[uiRole="ghost"]:disabled, QPushButton[iconOnly="true"]:disabled {
            color: #858b98; background: transparent; border-color: transparent;
        }
        QPushButton[iconOnly="true"] { padding: 0; }
        QToolButton { padding: 3px; font-size: 12px; }
        QWidget#tools QToolButton { min-width: 46px; }

        /* Only real primary actions and persistent checked tools are blue.
           A darker focus outline is independent from that selected state. */
        QPushButton[uiRole="primary"], QPushButton#previewPrint, QToolButton:checked {
            background: #3265ed; color: #fff; font-weight: 500; border-color: #3265ed;
        }
        QPushButton[uiRole="primary"], QPushButton#previewPrint { min-height: 20px; padding: 5px 13px; }
        QPushButton[uiRole="primary"]:hover, QPushButton#previewPrint:hover, QToolButton:checked:hover {
            background: #2454d5; border-color: #2454d5;
        }
        QPushButton[uiRole="primary"]:pressed, QPushButton#previewPrint:pressed, QToolButton:checked:pressed {
            background: #1e46b4; border-color: #1e46b4;
        }
        QPushButton[uiRole="primary"]:focus, QPushButton#previewPrint:focus, QToolButton:checked:focus {
            border: 1px solid #0e1939;
        }
        QPushButton[uiRole="primary"]:disabled, QPushButton#previewPrint:disabled, QToolButton:checked:disabled {
            color: #858b98; background: #f1f3f6; border-color: #dce0e7;
        }

        QPushButton#file { padding-right: 23px; }
        QPushButton#language::menu-indicator { image: none; width: 0; }
        QPushButton#input, QPushButton#series {
            background: #f2f4f8; border-color: #dce0e7; font-size: 14px; padding: 0 3px;
        }
        QPushButton#series { padding-right: 20px; }
        QPushButton#input:hover, QPushButton#series:hover { background: #e7eeff; border-color: #8993a7; }
        QPushButton#input:focus, QPushButton#series:focus { border-color: #3265ed; }
        QPushButton#input:disabled, QPushButton#series:disabled { background: #f6f7f9; color: #858b98; }
        QPushButton#locate, QPushButton#addMeasurement, QPushButton#editStyle, QPushButton#arrangeObjects {
            font-size: 13px; color: #254fae; padding: 4px 7px;
        }
        QPushButton#locate:disabled, QPushButton#addMeasurement:disabled,
        QPushButton#editStyle:disabled, QPushButton#arrangeObjects:disabled { color: #858b98; }
        QPushButton#fit, QPushButton#fitView, QPushButton#resetView {
            padding: 4px 7px; font-size: 13px;
        }

        /* No custom arrow assets: Fusion still paints the native glyphs and
           QComboBox/QAbstractSpinBox own the actual editor, popup and stepper. */
        QLineEdit {
            background: #fff; color: #232631;
            border: 1px solid #8993a7; border-radius: 5px;
            min-height: 18px; padding: 4px 6px;
            selection-background-color: #dce7ff; selection-color: #172f63;
        }
        QLineEdit:hover { border-color: #626978; }
        QLineEdit:focus { border-color: #3265ed; }
        QLineEdit:read-only { background: #f5f6f8; }
        QLineEdit:disabled {
            background: #f5f6f8; color: #858b98; border-color: #dce0e7;
        }
        QAbstractSpinBox QLineEdit, QComboBox QLineEdit {
            background: transparent; border: 0; border-radius: 0; padding: 0; min-height: 0;
        }
        QComboBox QAbstractItemView {
            background: #fff; border: 1px solid #dce0e7;
            selection-background-color: #ecf2ff; selection-color: #214bb4; outline: 0;
        }
        /* The entire 14 px handle remains draggable: the border creates a
           visual inset, not a CSS margin that reduces the hit target. */
        QScrollBar:vertical {
            background: #f2f4f7; width: 14px; margin: 0; border: 0;
        }
        QScrollBar:horizontal {
            background: #f2f4f7; height: 14px; margin: 0; border: 0;
        }
        QScrollBar::handle {
            background: #8290a6; border: 3px solid #f2f4f7; border-radius: 7px;
        }
        QScrollBar::handle:vertical { min-height: 22px; }
        QScrollBar::handle:horizontal { min-width: 22px; }
        QScrollBar::handle:hover, QScrollBar::handle:pressed { background: #626978; }
        QScrollBar::handle:focus { border-color: #98b3fc; background: #3265ed; }
        QScrollBar::handle:disabled { background: #c4cbd6; }
        QScrollBar::add-line, QScrollBar::sub-line { width: 0; height: 0; border: 0; background: transparent; }
        QScrollBar::add-page, QScrollBar::sub-page { background: transparent; }
        QAbstractScrollArea::corner { background: #f2f4f7; }

        QMenu { background: #fff; border: 1px solid #e1e4eb; padding: 5px; }
        QMenu::item { padding: 7px 15px; border-radius: 5px; }
        QMenu#drawingMenu::item:checked { background: #3265ed; color: white; }
        QMenu#drawingMenu::item:checked:selected { background: #2454d5; }
        QMenu::item:selected { background: #edf2ff; color: #214cc1; }
        QMenu::item:disabled { color: #9399a7; }
        QMenu::separator { height: 1px; background: #e5e7eb; margin: 5px; }
        QTabWidget::pane { border: 0; border-top: 1px solid #e4e6eb; background: white; }
        QTabBar { background: white; }
        QTabBar::tab {
            padding: 11px 13px; margin-left: 6px; border: 0; border-bottom: 2px solid transparent;
            background: white; color: #535967;
        }
        QTabBar::tab:selected { color: #2454ce; border-bottom-color: #3265ed; font-weight: 600; }
        QTabBar::tab:disabled { color: #9aa0ac; }
        QPlainTextEdit, QTreeWidget { background: white; border: 1px solid transparent; selection-background-color: #dce7ff; }
        QPlainTextEdit { color: #2b3347; selection-color: #172f63; }
        QPlainTextEdit:focus, QTreeWidget:focus { border-color: #3265ed; }
        QTreeWidget { outline: 0; }
        QTreeWidget::item { height: 32px; padding: 0 6px; }
        QTreeWidget::item:hover { background: #f4f6fa; }
        QTreeWidget::item:selected { background: #ecf2ff; color: #214bb4; }
        QTreeWidget::item:selected:focus { border-bottom: 1px solid #c6d5fc; }
    )");
}
