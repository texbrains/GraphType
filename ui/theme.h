#pragma once

#include <QApplication>
#include <QStyleFactory>

inline void configureApplication(QApplication &app) {
    app.setApplicationName("GraphType");
    app.setStyle(QStyleFactory::create("Fusion"));
    app.setStyleSheet(R"(
        QWidget { color: #202f43; font-size: 14px; }
        QWidget#studio { background: #ffffff; }
        QLabel#brand { color: #125c60; font-weight: bold; font-size: 21px; padding-right: 18px; }
        QLabel#heading { font-weight: bold; font-size: 15px; }
        QLabel#summary { color: #5d7087; }
        QPushButton { padding: 5px 12px; min-height: 21px; border-radius: 5px;
                      color: #31465e; border: 1px solid #d1dae4; background: #fff; }
        QPushButton:hover { background: #f0f6fb; border-color: #aab9ca; }
        QPushButton:pressed { background: #dae5ee; }
        QPushButton:checked { color: #085551; background: #dcf0ec; border-color: #68aaa1; }
        QPushButton#primary { background: #116964; color: #fff; border-color: #116964; }
        QPushButton#primary:hover { background: #085551; }
        QPushButton:disabled, QPushButton#primary:disabled {
            background: #f6f8fb; border-color: #e1e6ed; color: #8b98a7;
        }
        QPlainTextEdit, QTreeWidget { background: #f8fafc; border: 1px solid #dae1eb;
            border-radius: 5px; selection-background-color: #d2e9eb; selection-color: #14413f; }
        QPlainTextEdit { padding: 6px; color: #1b4055; }
        QPlainTextEdit:focus { border-color: #328581; }
        QTreeWidget::item { height: 29px; padding-left: 5px; }
        QTreeWidget::item:selected { background: #dcefed; color: #114d49; }
        QSplitter::handle { background: #e0e6ec; width: 1px; }
        QFrame#rule { background: #e0e6ec; max-height: 1px; }
    )");
}
