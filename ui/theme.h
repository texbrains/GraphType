#pragma once

#include <QApplication>
#include <QIcon>
#include <QStyleFactory>
#include <QStyleHints>

inline void configureApplication(QApplication &app) {
    app.setApplicationName("GraphType");
    app.setWindowIcon(QIcon(":/texbrains.svg"));
    app.styleHints()->setColorScheme(Qt::ColorScheme::Light);
    app.setStyle(QStyleFactory::create("Fusion"));
    auto font = app.font();
    font.setFamilies({font.family(), "Microsoft YaHei UI", "PingFang SC", "Noto Sans CJK SC"});
    font.setHintingPreference(QFont::PreferNoHinting);
    app.setFont(font);
    app.setStyleSheet(R"(
        QWidget { color: #232631; font-size: 14px; }
        QToolTip { background: #262d40; color: #fff; border: 0; padding: 6px 8px; font-size: 13px; }
        QDialog#shortcutGuide { background: white; }
        QLabel#shortcutHeading { font-weight: 600; color: #2454ce; padding: 4px 0; }
        QLabel#keycap { background: #f1f4fa; color: #353f56; border-radius: 5px; padding: 3px 8px; }
        QDialog#shortcutGuide QPushButton { background: #3265ed; color: white; padding: 6px 18px; }
        QDialog#shortcutGuide QPushButton:hover { background: #2454d5; }
        QWidget#studio, QWidget#header, QWidget#footer, QWidget#tools, Inspector { background: #fff; }
        QWidget#header, QWidget#properties { border-bottom: 1px solid #e4e6eb; }
        QWidget#footer { border-top: 1px solid #e4e6eb; }
        QWidget#tools { border-right: 1px solid #e4e6eb; }
        QFrame#separator { background: #e4e6eb; }
        QSplitter::handle { background: #e1e4ea; width: 1px; }
        QSplitter::handle:hover { background: #3265ed; }
        QLabel#title { font-weight: 600; }
        QLabel#notice, QLabel#summary, QLabel#kind, QLabel#key { font-size: 13px; color: #626978; }
        QLabel#objectName { font-size: 19px; font-weight: 600; }
        QWidget#properties QCheckBox { font-size: 13px; spacing: 5px; }
        QWidget#properties QCheckBox:disabled { color: #858b98; }
        QLabel#measure { font-weight: 500; }
        QLabel#empty { padding: 18px; color: #626978; }
        QPushButton, QToolButton {
            background: transparent; color: #343947; border: 1px solid transparent; border-radius: 7px;
            padding: 6px 10px;
        }
        QPushButton[iconOnly="true"], QPushButton#rename, QPushButton#color,
        QPushButton#swatch { padding: 0; }
        QPushButton:hover, QToolButton:hover { background: #f1f3f7; }
        QPushButton:pressed { background: #e7ebf3; }
        QPushButton:focus, QToolButton:focus { border-color: #85a5f8; }
        QPushButton#file { padding-right: 23px; }
        QPushButton#file::menu-indicator, QPushButton#series::menu-indicator {
            image: url(:/down.svg); subcontrol-position: right center; right: 7px;
        }
        QPushButton#language::menu-indicator { image: none; width: 0; }
        QPushButton#input, QPushButton#series { background: #f2f4f8; font-size: 14px; padding: 0 3px; }
        QPushButton#series { padding-right: 20px; }
        QPushButton#locate { background: #f4f6fa; color: #254fae; font-size: 13px; min-height: 21px; }
        QPushButton#addMeasurement {
            background: #f4f6fa; color: #254fae; font-size: 13px; padding: 4px 7px;
        }
        QPushButton#input:hover, QPushButton#series:hover, QPushButton#locate:hover,
        QPushButton#addMeasurement:hover { background: #e7eeff; }
        QPushButton#fit, QPushButton#fitView, QPushButton#resetView { padding: 4px 7px; font-size: 13px; }
        QToolButton { padding: 3px; min-width: 46px; font-size: 12px; }
        QToolButton:checked, QPushButton#apply, QPushButton#export, QPushButton#previewPrint {
            background: #3265ed; color: #fff; font-weight: 500;
        }
        QPushButton#apply, QPushButton#export, QPushButton#previewPrint { min-height: 20px; padding: 6px 13px; }
        QPushButton#apply:hover, QPushButton#export:hover, QPushButton#previewPrint:hover, QToolButton:checked:hover { background: #2454d5; }
        QPushButton#restore { border-color: #dce0e7; min-height: 20px; }
        QPushButton:disabled, QPushButton#fit:disabled { color: #9299a6; }
        QPushButton#apply:disabled, QPushButton#export:disabled, QPushButton#previewPrint:disabled, QPushButton#restore:disabled,
        QPushButton#locate:disabled, QPushButton#addMeasurement:disabled {
            background: #f6f7f9; color: #8b92a0; border-color: transparent;
        }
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
        QPlainTextEdit, QTreeWidget { background: white; border: 0; selection-background-color: #dce7ff; }
        QPlainTextEdit { color: #2b3347; selection-color: #172f63; }
        QTreeWidget { outline: 0; }
        QTreeWidget::item { height: 35px; padding: 0 6px; }
        QTreeWidget::item:hover { background: #f4f6fa; }
        QTreeWidget::item:selected { background: #ecf2ff; color: #214bb4; }
        QTreeWidget::item:selected:focus { border-bottom: 1px solid #c6d5fc; }
    )");
}
