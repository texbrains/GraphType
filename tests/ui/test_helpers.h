#pragma once

#include "canvas/canvas.h"
#include "studio.h"

#include <QApplication>
#include <QDeadlineTimer>
#include <QThread>
#include <QHash>
#include <QKeyEvent>
#include <QMouseEvent>
#include <QPlainTextEdit>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

#include <optional>
#include <utility>

inline void check(bool passed, const char *message) {
    if (!passed)
        qFatal("%s", message);
}

// Object rows are nested under disclosure-only type groups.
inline QTreeWidgetItem *objectItem(QTreeWidget *objects, const QString &name) {
    const auto rows = objects->findItems(name, Qt::MatchExactly | Qt::MatchRecursive);
    for (auto *row : rows) {
        if (row->data(0, Qt::UserRole).toLongLong())
            return row;
    }
    qFatal("Missing object row '%s'", qPrintable(name));
    return nullptr;
}

inline int objectCount(QTreeWidget *objects) {
    int count = 0;
    for (QTreeWidgetItemIterator it(objects); *it; ++it)
        count += (*it)->data(0, Qt::UserRole).toLongLong() != 0;
    return count;
}

inline void waitFor(auto done, const char *message) {
    QDeadlineTimer deadline(10000);
    while (!done()) {
        check(!deadline.hasExpired(), message);
        QCoreApplication::processEvents();
        QThread::yieldCurrentThread();
    }
}

inline void waitIdle(const Studio &studio) {
    waitFor([&] { return studio.idle(); }, "Editor did not finish its request");
    QApplication::processEvents();
}

inline QJsonObject request(Session &session, const QJsonObject &command) {
    std::optional<QJsonObject> reply;
    session.enqueue([&](Session::Step step) {
        step.request(command, [&, step](const QJsonObject &value) {
            reply = value;
            step.finish(value["ok"].toBool());
        });
    });
    waitFor([&] { return reply.has_value(); }, "Missing reference engine reply");
    return *reply;
}

inline QHash<QString, QJsonObject> points(const QJsonObject &frame) {
    QHash<QString, QJsonObject> result;
    for (const auto value : frame["upsert"].toArray()) {
        const auto part = value.toObject();
        if (part["layer"].toInt() == 2) {
            const auto point = part["point"].toObject();
            result.insert(point["name"].toString(), point);
        }
    }
    return result;
}

inline QPoint location(const Canvas &canvas, const QJsonObject &point) {
    return canvas.toWidget({point["px"].toDouble(), point["py"].toDouble()}).toPoint();
}

inline void ctrlEnter(QPlainTextEdit *editor) {
    for (auto type : {QEvent::KeyPress, QEvent::KeyRelease}) {
        QKeyEvent event(type, Qt::Key_Return, Qt::ControlModifier);
        QApplication::sendEvent(editor, &event);
    }
    QApplication::processEvents();
}

inline void mouse(QWidget *target, QEvent::Type type, QPointF position) {
    auto button = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
    auto buttons = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
    QMouseEvent event(type, position, target->mapToGlobal(position), button, buttons, Qt::NoModifier);
    QApplication::sendEvent(target, &event);
}

void checkInteractions(Studio &studio, const QJsonObject &scene);
void checkWorkspace(Studio &studio);
void checkSourceFolding();
void checkSourcePolicy();
void checkDocumentTransactions();
void checkDiagnosticBundle();
void checkNumericalDialogs();
void checkRegionDialogs();
void checkCurveOperationDialogs();
void checkWindowPlacement();
void checkPublicationRegion();
void checkFreeCanvas();
void checkLanguageSwitch();
void checkMultiInspector();
void checkP0BatchWorkspace();
void checkArrangement();
void checkSnapping();
void checkPrintPreview();
void checkFileDrop();
void checkFileAssociation();
void checkMeasurements(Studio &studio);
void checkObjectState();
void checkDeletion();
void checkConstructionTools();
void checkPathTools();
void checkDirectDrawing();
void checkDirectConstruction1B();
void checkSelectionConstruction2();
void checkStyles();
void checkFeedback();
void checkTheme();
void checkReviewCloseout();
void checkRecovery();
void checkAutosaveDialog();
int autosaveExitChild(const QString &directory, const QString &mode);

#ifdef _WIN32
void checkEmfPlayback(const QString &file);
#endif
