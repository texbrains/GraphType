#pragma once

#include "session.h"
#include <QAction>
#include <QJsonArray>
#include <QWidget>
#include <deque>
#include <functional>

class Canvas;
class Inspector;
class QLabel;
class QPlainTextEdit;
class QPushButton;

class Studio final : public QWidget {
    Q_OBJECT

public:
    using Completion = std::function<void(bool)>;

    Studio();
    bool idle() const;
    void openFile(const QString &filename, Completion done = {});
    void saveFile(const QString &filename, Completion done = {});
    void exportFile(const QString &filename, Completion done = {});

signals:
    void previewApplied(double x, double y);

private:
    void closeEvent(QCloseEvent *event) override;
    bool eventFilter(QObject *watched, QEvent *event) override;
    using Operation = std::function<void(Completion)>;
    struct Job {
        Operation start;
        Completion done;
    };
    void enqueue(Operation start, Completion done = {});
    void dispatch();
    void queueDrag(QJsonObject command, bool preview);
    void submit(const QJsonObject &command, Completion done = {});
    void edit(const QJsonObject &command, Completion done);
    bool pending() const;
    void apply();
    void updateControls();
    void createCommands();
    void updateCommands();
    static void bindButton(QPushButton *button, QAction *command);
    void showContextMenu(qint64 id, QPoint globalPosition);
    void showShortcuts();
    void showPalette();
    void showExamples();
    void openExample(const QString &id);
    void addFormula(qint64 id);
    void showNotice(const QString &message, bool problem = false);
    void updateDocument(const QJsonObject &reply, bool newDocument);
    QWidget *createHeader();
    QWidget *createTools();
    void addObject(const QString &prefix, const QString &expression);

    void confirmClose(Completion done);
    void newDrawing(const QString &contents = {});
    void loadDrawing(const QString &filename, Completion done);
    bool write(const QString &path, const QByteArray &bytes);
    void open();
    void save(bool copy);
    QString savePath(bool copy);
    void storeDrawing(const QString &filename, Completion done);
    void exportSvg();

    Session session;
    std::deque<Job> jobs;
    std::deque<QJsonObject> moves;
    bool active = false;
    bool dragging = false;
    bool closing = false;
    bool closePending = false;
    QJsonObject document;
    QJsonArray diagnostics;
    bool canUndo = false;
    bool canRedo = false;
    QJsonObject saved;
    QString path;
    Canvas *canvas;
    Inspector *panel;
    QPlainTextEdit *source;
    QLabel *title;
    QLabel *notice;
    QLabel *summary;
    struct Commands {
        QAction *newFile, *open, *save, *saveAs, *exportSvg;
        QAction *undo, *redo, *sidebar, *fit, *shortcuts;
        QAction *palette, *examples, *zoomIn, *zoomOut, *resetView, *resetLabel;
        QAction *rename, *color, *locate, *apply, *restore;
        QAction *select, *cancel;
        QList<QAction *> tools;
    } commands;
};
