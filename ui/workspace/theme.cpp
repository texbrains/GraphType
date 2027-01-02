#include "theme.h"

#include <QAbstractSpinBox>
#include <QApplication>
#include <QFont>
#include <QIcon>
#include <QPalette>
#include <QPainter>
#include <QPainterPath>
#include <QProxyStyle>
#include <QStyleOption>
#include <QStyleFactory>
#include <QStyleHints>
#include <QSettings>
#include <QScopedValueRollback>
#include <QWidget>
#include <QTimer>

namespace {
const Theme::Colors light = {
    QColor("#ffffff"), // surface
    QColor("#ffffff"), // window
    QColor("#f5f6f8"), // raised
    QColor("#232631"), // text
    QColor("#626978"), // muted
    QColor("#636e80"), // subtle
    QColor("#858b98"), // disabled
    QColor("#343947"), // buttonText
    QColor("#414756"), // icon
    QColor("#8993a7"), // border
    QColor("#e4e6eb"), // line
    QColor("#dce0e7"), // borderMuted
    QColor("#f1f3f7"), // hover
    QColor("#e7ebf3"), // pressed
    QColor("#3265ed"), // accent
    QColor("#3265ed"), // primary
    QColor("#2454d5"), // primaryHover
    QColor("#1e46b4"), // primaryPressed
    QColor("#ffffff"), // onPrimary
    QColor("#0e1939"), // focusOutline
    QColor("#2454ce"), // accentText
    QColor("#ecf2ff"), // selection
    QColor("#dce7ff"), // selectionStrong
    QColor("#214bb4"), // selectionText
    QColor("#c6d5fc"), // selectionEdge
    QColor("#172f63"), // entrySelectionText
    QColor("#f2f4f8"), // input
    QColor("#f2f4f7"), // scrollTrack
    QColor("#75849a"), // scrollThumb
    QColor("#c4cbd6"), // scrollDisabled
    QColor("#f4f6fa"), // groupBackground
    QColor("#4b5569"), // groupText
    QColor("#262d40"), // tooltipBg
    QColor("#ffffff"), // tooltipText
    QColor("#2b3347"), // codeText
    QColor("#8150a8"), // codeString
    QColor("#686e7b"), // codeComment
    QColor("#2354ca"), // codeFunction
    QColor("#95471f"), // codeNumber
    QColor("#96371f"), // errorText
    QColor("#c76650"), // errorBorder
    QColor("#fff0ed"), // errorBg
    QColor("#704609"), // warningText
    QColor("#c18b37"), // warningBorder
    QColor("#fff7e7"), // warningBg
    QColor("#22583a"), // successText
    QColor("#5b9673"), // successBorder
    QColor("#edf7f1"), // successBg
    QColor("#f4f5f8"), // desk
    QColor("#d6dbe5"), // deskDot
    QColor("#dde1e8"), // paperEdge
    QColor("#1c2029"), // wordmark
};
const Theme::Colors dark = {
    QColor("#24272e"), // surface
    QColor("#20232a"), // window
    QColor("#2c3039"), // raised
    QColor("#e9edf4"), // text
    QColor("#b6bfce"), // muted
    QColor("#a0aaba"), // subtle
    QColor("#828d9f"), // disabled
    QColor("#e2e8f1"), // buttonText
    QColor("#cbd4e3"), // icon
    QColor("#79869a"), // border
    QColor("#363d48"), // line
    QColor("#414a57"), // borderMuted
    QColor("#343c49"), // hover
    QColor("#404c60"), // pressed
    QColor("#729aff"), // accent
    QColor("#365fc9"), // primary
    QColor("#426fdf"), // primaryHover
    QColor("#2b50b3"), // primaryPressed
    QColor("#ffffff"), // onPrimary
    QColor("#d0dfff"), // focusOutline
    QColor("#a8c0ff"), // accentText
    QColor("#33496b"), // selection
    QColor("#405b83"), // selectionStrong
    QColor("#e0ebff"), // selectionText
    QColor("#5d7cb3"), // selectionEdge
    QColor("#f1f5ff"), // entrySelectionText
    QColor("#292e38"), // input
    QColor("#262a33"), // scrollTrack
    QColor("#66768b"), // scrollThumb
    QColor("#414a58"), // scrollDisabled
    QColor("#2c323d"), // groupBackground
    QColor("#c2ccdc"), // groupText
    QColor("#343d50"), // tooltipBg
    QColor("#f0f4ff"), // tooltipText
    QColor("#e0e7f2"), // codeText
    QColor("#d4a5f3"), // codeString
    QColor("#a0aebe"), // codeComment
    QColor("#a8c4ff"), // codeFunction
    QColor("#f4bb91"), // codeNumber
    QColor("#ffb4a6"), // errorText
    QColor("#b56c60"), // errorBorder
    QColor("#492b2a"), // errorBg
    QColor("#f5d19c"), // warningText
    QColor("#987644"), // warningBorder
    QColor("#423524"), // warningBg
    QColor("#a5e3bc"), // successText
    QColor("#538969"), // successBorder
    QColor("#233d31"), // successBg
    QColor("#1a1d23"), // desk
    QColor("#373f4d"), // deskDot
    QColor("#646e7c"), // paperEdge
    QColor("#f3f5fa"), // wordmark
};
const Theme::Colors *activeColors = &light;
Theme::Controller *manager = nullptr;
constexpr auto setting = "workspace/theme";

// Fusion still supplies the native arrow primitives and owns all widget event
// handling. Only the frame and subcontrol metrics change. QSS-painted arrow
// buttons otherwise disappear on some Qt platforms without image resources.
class WorkspaceStyle final : public QProxyStyle {
public:
    WorkspaceStyle() : QProxyStyle(QStyleFactory::create("Fusion")) {}

    void drawPrimitive(PrimitiveElement element, const QStyleOption *option, QPainter *painter,
                       const QWidget *widget = nullptr) const override {
        QProxyStyle::drawPrimitive(element, option, painter, widget);
        if (Theme::colors().surface.lightness() > 128 ||
            (element != PE_IndicatorCheckBox && element != PE_IndicatorRadioButton)) return;
        const auto &c = Theme::colors();
        painter->save();
        painter->setRenderHint(QPainter::Antialiasing);
        painter->setPen(option->state & State_Enabled ? c.border : c.borderMuted);
        painter->setBrush(Qt::NoBrush);
        const QRectF frame = QRectF(option->rect).adjusted(.5, .5, -.5, -.5);
        if (element == PE_IndicatorRadioButton) painter->drawEllipse(frame);
        else painter->drawRoundedRect(frame, 2, 2);
        painter->restore();
    }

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
        const auto &c = Theme::colors();
        const QColor background = !enabled || readOnly ? c.raised : c.surface;
        const QColor border = !enabled ? c.borderMuted : focus ? c.accent : hover ? c.muted : c.border;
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
            painter->fillRect(rect, (pressed ? c.selectionStrong : hot ? c.pressed : c.raised));
            painter->setPen(c.line);
            const int x = option->direction == Qt::RightToLeft ? rect.right() : rect.left();
            painter->drawLine(x, rect.top(), x, rect.bottom());
            if (part == SC_SpinBoxDown)
                painter->drawLine(rect.left(), rect.top(), rect.right(), rect.top());
            QStyleOption glyph;
            glyph.direction = option->direction;
            glyph.palette = option->palette;
            glyph.palette.setColor(QPalette::ButtonText, (available ? c.buttonText : c.disabled));
            glyph.palette.setColor(QPalette::WindowText, (available ? c.buttonText : c.disabled));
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



void applyPalette(QApplication &app) {
    const auto &c = Theme::colors();
    auto p = app.style()->standardPalette();
    p.setColor(QPalette::Window, c.window);
    p.setColor(QPalette::Base, c.surface);
    p.setColor(QPalette::AlternateBase, c.raised);
    p.setColor(QPalette::Button, c.surface);
    p.setColor(QPalette::Text, c.text);
    p.setColor(QPalette::WindowText, c.text);
    p.setColor(QPalette::ButtonText, c.buttonText);
    p.setColor(QPalette::PlaceholderText, c.muted);
    p.setColor(QPalette::Accent, c.accent);
    p.setColor(QPalette::Highlight, c.selectionStrong);
    p.setColor(QPalette::HighlightedText, c.entrySelectionText);
    p.setColor(QPalette::ToolTipBase, c.tooltipBg);
    p.setColor(QPalette::ToolTipText, c.tooltipText);
    p.setColor(QPalette::Link, c.accentText);
    p.setColor(QPalette::LinkVisited, c.codeString);
    p.setColor(QPalette::Light, c.hover);
    p.setColor(QPalette::Midlight, c.raised);
    p.setColor(QPalette::Mid, c.borderMuted);
    p.setColor(QPalette::Dark, c.border);
    p.setColor(QPalette::Shadow, c.desk);
    for (auto role : {QPalette::Text,QPalette::WindowText,QPalette::ButtonText,QPalette::PlaceholderText})
        p.setColor(QPalette::Disabled, role, c.disabled);
    p.setColor(QPalette::Disabled, QPalette::Base, c.raised);
    p.setColor(QPalette::Disabled, QPalette::Button, c.raised);
    app.setPalette(p);
    app.setStyleSheet(Theme::css(R"(

        QWidget { color: %{text}; font-size: 14px; }
        QWidget:disabled { color: %{disabled}; }
        QDialog { background: %{surface}; }
        QToolTip { background: %{tooltipBg}; color: %{tooltipText}; border: 0; padding: 6px 8px; font-size: 13px; }
        QDialog#shortcutGuide, QScrollArea#shortcutScroll, QWidget#shortcutColumns, QWidget#shortcutSection { background: %{surface}; }
        QLabel#shortcutHeading { font-weight: 600; color: %{accentText}; padding: 2px 0; }
        QLabel#keycap { background: %{groupBackground}; color: %{groupText}; border-radius: 4px; padding: 1px 6px; }
        QWidget#studio, QWidget#header, QWidget#footer, QWidget#tools, Inspector { background: %{surface}; }
        QWidget#header, QWidget#properties { border-bottom: 1px solid %{line}; }
        QWidget#footer { border-top: 1px solid %{line}; }
        QWidget#tools { border-right: 1px solid %{line}; }
        QFrame#separator { background: %{line}; }

        /* Seven logical pixels are draggable, but only one is a visible rule. */
        QSplitter::handle:horizontal {
            background: qlineargradient(x1:0, y1:0, x2:1, y2:0,
                stop:0 %{surface}, stop:0.42 %{surface}, stop:0.43 %{line},
                stop:0.57 %{line}, stop:0.58 %{surface}, stop:1 %{surface});
        }
        QSplitter::handle:vertical {
            background: qlineargradient(x1:0, y1:0, x2:0, y2:1,
                stop:0 %{surface}, stop:0.42 %{surface}, stop:0.43 %{line},
                stop:0.57 %{line}, stop:0.58 %{surface}, stop:1 %{surface});
        }
        QSplitter::handle:hover, QSplitter::handle:pressed { background: %{accent}; }
        QLabel#title { font-weight: 600; }
        QLabel#notice, QLabel#summary, QLabel#kind, QLabel#key { font-size: 13px; color: %{muted}; }
        QLabel#objectName { font-size: 19px; font-weight: 600; }
        QWidget#properties QCheckBox { font-size: 13px; spacing: 5px; }
        QWidget#properties QCheckBox:disabled { color: %{disabled}; }
        QLabel#measure { font-weight: 500; }
        QLabel#empty { padding: 18px; color: %{muted}; }

        QPushButton, QToolButton {
            color: %{buttonText}; background: %{surface};
            border: 1px solid %{border}; border-radius: 5px;
            min-height: 18px; padding: 4px 10px;
        }
        QPushButton:hover, QToolButton:hover { background: %{hover}; }
        QPushButton:pressed, QToolButton:pressed { background: %{pressed}; }
        QPushButton:focus, QToolButton:focus { border-color: %{accent}; }
        QPushButton:disabled, QToolButton:disabled {
            background: %{raised}; border-color: %{borderMuted}; color: %{disabled};
        }

        /* Ghost controls have a real (transparent) border so focus never
           moves the contents or changes the tool geometry. */
        QToolButton, QPushButton[uiRole="ghost"], QPushButton[iconOnly="true"] {
            background: transparent; border-color: transparent;
        }
        QToolButton:hover, QPushButton[uiRole="ghost"]:hover, QPushButton[iconOnly="true"]:hover {
            background: %{hover};
        }
        QToolButton:pressed, QPushButton[uiRole="ghost"]:pressed, QPushButton[iconOnly="true"]:pressed {
            background: %{pressed};
        }
        QToolButton:focus, QPushButton[uiRole="ghost"]:focus, QPushButton[iconOnly="true"]:focus {
            border-color: %{accent};
        }
        QToolButton:disabled, QPushButton[uiRole="ghost"]:disabled, QPushButton[iconOnly="true"]:disabled {
            color: %{disabled}; background: transparent; border-color: transparent;
        }
        QPushButton[iconOnly="true"] { padding: 0; }
        QToolButton { padding: 3px; font-size: 12px; }
        QWidget#tools QToolButton { min-width: 34px; }
        /* Contextual construction actions are commands, not static labels. */
        QWidget#selectionActions QToolButton {
            background: %{raised}; border-color: %{borderMuted}; padding: 3px 5px;
        }
        QWidget#selectionActions QToolButton:hover { background: %{hover}; border-color: %{border}; }
        QWidget#selectionActions QToolButton:pressed { background: %{pressed}; }
        QWidget#selectionActions QToolButton:focus { border-color: %{accent}; }
        QWidget#selectionActions QToolButton:disabled { color: %{disabled}; background: %{surface}; }


        /* Only real primary actions and persistent checked tools are blue.
           A darker focus outline is independent from that selected state. */
        QPushButton[uiRole="primary"], QPushButton#previewPrint, QToolButton:checked {
            background: %{primary}; color: %{onPrimary}; font-weight: 500; border-color: %{primary};
        }
        QPushButton[uiRole="primary"], QPushButton#previewPrint { min-height: 20px; padding: 5px 13px; }
        QPushButton[uiRole="primary"]:hover, QPushButton#previewPrint:hover, QToolButton:checked:hover {
            background: %{primaryHover}; border-color: %{primaryHover};
        }
        QPushButton[uiRole="primary"]:pressed, QPushButton#previewPrint:pressed, QToolButton:checked:pressed {
            background: %{primaryPressed}; border-color: %{primaryPressed};
        }
        QPushButton[uiRole="primary"]:focus, QPushButton#previewPrint:focus, QToolButton:checked:focus {
            border: 1px solid %{focusOutline};
        }
        QPushButton[uiRole="primary"]:disabled, QPushButton#previewPrint:disabled, QToolButton:checked:disabled {
            color: %{disabled}; background: %{raised}; border-color: %{borderMuted};
        }

        QPushButton#file { padding-right: 23px; }
        QPushButton#language::menu-indicator, QPushButton#appearance::menu-indicator { image: none; width: 0; }
        QPushButton#input, QPushButton#series {
            background: %{input}; border-color: %{borderMuted}; font-size: 14px; padding: 0 3px;
        }
        QPushButton#series { padding-right: 20px; }
        QPushButton#input:hover, QPushButton#series:hover { background: %{selection}; border-color: %{border}; }
        QPushButton#input:focus, QPushButton#series:focus { border-color: %{accent}; }
        QPushButton#input:disabled, QPushButton#series:disabled { background: %{raised}; color: %{disabled}; }
        QPushButton#locate, QPushButton#addMeasurement, QPushButton#editStyle, QPushButton#arrangeObjects {
            font-size: 13px; color: %{accentText}; padding: 4px 7px;
        }
        QPushButton#locate:disabled, QPushButton#addMeasurement:disabled,
        QPushButton#editStyle:disabled, QPushButton#arrangeObjects:disabled { color: %{disabled}; }
        QPushButton#fit, QPushButton#fitView, QPushButton#resetView {
            padding: 4px 7px; font-size: 13px;
        }

        /* No custom arrow assets: Fusion still paints the native glyphs and
           QComboBox/QAbstractSpinBox own the actual editor, popup and stepper. */
        QLineEdit {
            background: %{surface}; color: %{text};
            border: 1px solid %{border}; border-radius: 5px;
            min-height: 18px; padding: 4px 6px;
            selection-background-color: %{selectionStrong}; selection-color: %{entrySelectionText};
        }
        QLineEdit:hover { border-color: %{muted}; }
        QLineEdit:focus { border-color: %{accent}; }
        QLineEdit:read-only { background: %{raised}; }
        QLineEdit:disabled {
            background: %{raised}; color: %{disabled}; border-color: %{borderMuted};
        }
        QAbstractSpinBox QLineEdit, QComboBox QLineEdit {
            background: transparent; border: 0; border-radius: 0; padding: 0; min-height: 0;
        }
        QComboBox QAbstractItemView {
            background: %{surface}; border: 1px solid %{borderMuted};
            selection-background-color: %{selection}; selection-color: %{selectionText}; outline: 0;
        }
        /* The entire 14 px handle remains draggable: the border creates a
           visual inset, not a CSS margin that reduces the hit target. */
        QScrollBar:vertical {
            background: %{scrollTrack}; width: 14px; margin: 0; border: 0;
        }
        QScrollBar:horizontal {
            background: %{scrollTrack}; height: 14px; margin: 0; border: 0;
        }
        QScrollBar::handle {
            background: %{scrollThumb}; border: 3px solid %{scrollTrack}; border-radius: 7px;
        }
        QScrollBar::handle:vertical { min-height: 22px; }
        QScrollBar::handle:horizontal { min-width: 22px; }
        QScrollBar::handle:hover, QScrollBar::handle:pressed { background: %{muted}; }
        QScrollBar::handle:focus { border-color: %{selectionEdge}; background: %{accent}; }
        QScrollBar::handle:disabled { background: %{scrollDisabled}; }
        QScrollBar::add-line, QScrollBar::sub-line { width: 0; height: 0; border: 0; background: transparent; }
        QScrollBar::add-page, QScrollBar::sub-page { background: transparent; }
        QAbstractScrollArea::corner { background: %{scrollTrack}; }

        QMenu { background: %{surface}; border: 1px solid %{line}; padding: 5px; }
        QMenu::item { padding: 7px 15px; border-radius: 5px; }
        QMenu#drawingMenu::item:checked { background: %{primary}; color: %{onPrimary}; }
        QMenu#drawingMenu::item:checked:selected { background: %{primaryHover}; }
        QMenu::item:selected { background: %{selection}; color: %{selectionText}; }
        QMenu::item:disabled { color: %{disabled}; }
        QMenu::separator { height: 1px; background: %{line}; margin: 5px; }
        QTabWidget::pane { border: 0; border-top: 1px solid %{line}; background: %{surface}; }
        QTabBar { background: %{surface}; }
        QTabBar::tab {
            padding: 11px 13px; margin-left: 6px; border: 0; border-bottom: 2px solid transparent;
            background: %{surface}; color: %{muted};
        }
        QTabBar::tab:selected { color: %{accentText}; border-bottom-color: %{accent}; font-weight: 600; }
        QTabBar::tab:disabled { color: %{disabled}; }
        QPlainTextEdit, QTreeWidget { background: %{surface}; border: 1px solid transparent; selection-background-color: %{selectionStrong}; }
        QPlainTextEdit { color: %{codeText}; selection-color: %{entrySelectionText}; }
        QPlainTextEdit:focus, QTreeWidget:focus { border-color: %{accent}; }
        QTreeWidget { outline: 0; }
        QTreeWidget::item { height: 32px; padding: 0 6px; }
        QTreeWidget::item:hover { background: %{groupBackground}; }
        QTreeWidget::item:selected { background: %{selection}; color: %{selectionText}; }
        QTreeWidget::item:selected:focus { border-bottom: 1px solid %{selectionEdge}; }

        QLabel[tone="error"], QLabel#notice[tone="error"], QLineEdit[tone="error"] { color: %{errorText}; }
        QLabel[tone="muted"], QLabel#notice[tone="muted"] { color: %{muted}; }
        QLabel#objectDiagnostic { color: %{warningText}; background: %{warningBg}; border-bottom:1px solid %{warningBorder}; padding:7px; }
        QLabel#sourceError { color: %{errorText}; background: %{errorBg}; border:1px solid %{errorBorder}; border-radius:4px; padding:5px; }
        QFrame#feedbackBar[tone="warning"] { background: %{warningBg}; border:1px solid %{warningBorder}; border-radius:6px; }
        QFrame#feedbackBar[tone="warning"] QLabel { color: %{warningText}; }
        QFrame#feedbackBar[tone="error"] { background: %{errorBg}; border:1px solid %{errorBorder}; border-radius:6px; }
        QFrame#feedbackBar[tone="error"] QLabel { color: %{errorText}; }
        QFrame#successToast { background: %{successBg}; border:1px solid %{successBorder}; border-radius:6px; }
        QFrame#successToast QLabel { color: %{successText}; }
        QDialog[picker="true"] QLineEdit { padding: 8px; font-size:16px; }
        QDialog[picker="true"] QListWidget { border:0; background:%{surface}; outline:0; }
        QDialog[picker="true"] QListWidget::item { height:36px; padding:0 10px; border-radius:6px; }
        QDialog[picker="true"] QListWidget::item:hover { background:%{groupBackground}; }
        QDialog[picker="true"] QListWidget::item:selected { background:%{selection}; color:%{selectionText}; }
        QDialog[picker="true"] QListWidget::item:disabled { color:%{disabled}; }
        QDialog[picker="true"] QLabel { font-size:13px; color:%{muted}; padding:4px; }
        QDialog#styleEditor QLabel { color:%{muted}; }
        QSlider::groove:horizontal { height:4px; background:%{line}; border-radius:2px; }
        QSlider::sub-page:horizontal { background:%{accent}; border-radius:2px; }
        QSlider::handle:horizontal { background:%{surface}; border:2px solid %{accent}; border-radius:7px; width:10px; margin:-5px 0; }
        QSlider::handle:disabled { border-color:%{disabled}; }
        QHeaderView::section { background:%{raised}; color:%{text}; border:0; border-bottom:1px solid %{line}; padding:3px 5px; }
        QGroupBox { border:1px solid %{line}; border-radius:5px; margin-top:10px; padding-top:8px; }
        QGroupBox::title { subcontrol-origin:margin; subcontrol-position:top left; padding:0 5px; }
)"));
}
}

const Theme::Colors &Theme::colors() { return *activeColors; }
QString Theme::css(QString rules) {
    const auto &c = colors();
    rules.replace("%{surface}", c.surface.name());
    rules.replace("%{window}", c.window.name());
    rules.replace("%{raised}", c.raised.name());
    rules.replace("%{text}", c.text.name());
    rules.replace("%{muted}", c.muted.name());
    rules.replace("%{subtle}", c.subtle.name());
    rules.replace("%{disabled}", c.disabled.name());
    rules.replace("%{buttonText}", c.buttonText.name());
    rules.replace("%{icon}", c.icon.name());
    rules.replace("%{border}", c.border.name());
    rules.replace("%{line}", c.line.name());
    rules.replace("%{borderMuted}", c.borderMuted.name());
    rules.replace("%{hover}", c.hover.name());
    rules.replace("%{pressed}", c.pressed.name());
    rules.replace("%{accent}", c.accent.name());
    rules.replace("%{primary}", c.primary.name());
    rules.replace("%{primaryHover}", c.primaryHover.name());
    rules.replace("%{primaryPressed}", c.primaryPressed.name());
    rules.replace("%{onPrimary}", c.onPrimary.name());
    rules.replace("%{focusOutline}", c.focusOutline.name());
    rules.replace("%{accentText}", c.accentText.name());
    rules.replace("%{selection}", c.selection.name());
    rules.replace("%{selectionStrong}", c.selectionStrong.name());
    rules.replace("%{selectionText}", c.selectionText.name());
    rules.replace("%{selectionEdge}", c.selectionEdge.name());
    rules.replace("%{entrySelectionText}", c.entrySelectionText.name());
    rules.replace("%{input}", c.input.name());
    rules.replace("%{scrollTrack}", c.scrollTrack.name());
    rules.replace("%{scrollThumb}", c.scrollThumb.name());
    rules.replace("%{scrollDisabled}", c.scrollDisabled.name());
    rules.replace("%{groupBackground}", c.groupBackground.name());
    rules.replace("%{groupText}", c.groupText.name());
    rules.replace("%{tooltipBg}", c.tooltipBg.name());
    rules.replace("%{tooltipText}", c.tooltipText.name());
    rules.replace("%{codeText}", c.codeText.name());
    rules.replace("%{codeString}", c.codeString.name());
    rules.replace("%{codeComment}", c.codeComment.name());
    rules.replace("%{codeFunction}", c.codeFunction.name());
    rules.replace("%{codeNumber}", c.codeNumber.name());
    rules.replace("%{errorText}", c.errorText.name());
    rules.replace("%{errorBorder}", c.errorBorder.name());
    rules.replace("%{errorBg}", c.errorBg.name());
    rules.replace("%{warningText}", c.warningText.name());
    rules.replace("%{warningBorder}", c.warningBorder.name());
    rules.replace("%{warningBg}", c.warningBg.name());
    rules.replace("%{successText}", c.successText.name());
    rules.replace("%{successBorder}", c.successBorder.name());
    rules.replace("%{successBg}", c.successBg.name());
    rules.replace("%{desk}", c.desk.name());
    rules.replace("%{deskDot}", c.deskDot.name());
    rules.replace("%{paperEdge}", c.paperEdge.name());
    rules.replace("%{wordmark}", c.wordmark.name());
    return rules;
}

QString Theme::key(Mode mode) {
    switch (mode) {
    case Mode::Light: return "light";
    case Mode::Dark: return "dark";
    case Mode::System: return "system";
    }
    return "system";
}
Theme::Mode Theme::modeFromKey(const QString &value) {
    if (value == "light") return Mode::Light;
    if (value == "dark") return Mode::Dark;
    return Mode::System;
}

void Theme::setTone(QWidget *widget, const QString &tone) {
    if (widget->property("tone").toString() == tone) return;
    widget->setProperty("tone", tone);
    widget->style()->unpolish(widget);
    widget->style()->polish(widget);
    for (auto *child : widget->findChildren<QWidget *>()) {
        child->style()->unpolish(child);
        child->style()->polish(child);
        child->update();
    }
    widget->update();
}

Theme::Controller::Controller(QApplication &app) : QObject(&app), app(app) {
    connect(app.styleHints(), &QStyleHints::colorSchemeChanged, this, [this](Qt::ColorScheme) {
        if (!updating && preference == Mode::System)
            QTimer::singleShot(0, this, [this] { if (preference == Mode::System) apply(); });
    });
    setMode(modeFromKey(QSettings().value(setting, "system").toString()), false);
}

bool Theme::Controller::setMode(Mode mode, bool persist) {
    const bool changedMode = preference != mode;
    preference = mode;
    {
        QScopedValueRollback guard(updating, true);
        if (mode == Mode::System) app.styleHints()->unsetColorScheme();
        else app.styleHints()->setColorScheme(mode == Mode::Dark ? Qt::ColorScheme::Dark : Qt::ColorScheme::Light);
    }
    apply(changedMode);
    if (!persist) return true;
    QSettings settings;
    settings.setValue(setting, key(mode));
    settings.sync();
    return settings.status() == QSettings::NoError;
}

void Theme::Controller::apply(bool force) {
    const bool next = preference == Mode::Dark ||
        (preference == Mode::System && app.styleHints()->colorScheme() == Qt::ColorScheme::Dark);
    if (initialized && next == effectiveDark && !force) return;
    initialized = true;
    effectiveDark = next;
    activeColors = next ? &::dark : &light;
    QScopedValueRollback guard(updating, true);
    applyPalette(app);
    emit changed();
}

Theme::Controller &Theme::controller() {
    Q_ASSERT(manager);
    return *manager;
}

void configureApplication(QApplication &app) {
    app.setApplicationName("GraphType");
    app.setOrganizationName("texbrains");
    app.setWindowIcon(QIcon(":/texbrains.svg"));
    app.setStyle(new WorkspaceStyle);
    auto font = app.font();
    font.setFamilies({font.family(), "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC"});
    font.setHintingPreference(QFont::PreferNoHinting);
    app.setFont(font);
    manager = new Theme::Controller(app);
}
