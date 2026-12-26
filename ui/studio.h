#pragma once

#include "session.h"
#include <QJsonArray>
#include <QWidget>

class Canvas;
class QLabel;
class QPlainTextEdit;
class QPushButton;
class QTreeWidget;

class Studio final : public QWidget {
    Q_OBJECT

public:
    Studio();
    bool openFile(const QString &filename);
    bool saveFile(const QString &filename);
    bool exportFile(const QString &filename);

private:
    void closeEvent(QCloseEvent *event) override;
    bool eventFilter(QObject *watched, QEvent *event) override;
    bool submit(const QJsonObject &command, bool preview = false);
    bool pending() const;
    bool apply();
    void updateControls();
    void showNotice(const QString &message, bool problem = false);
    void updateDocument(const QJsonObject &reply);
    void listObjects(const QJsonArray &rows);
    void addObject(const QString &prefix, const QString &expression);
    void renameObject();
    void chooseColor();

    bool confirmClose();
    bool write(const QString &path, const QByteArray &bytes);
    void open();
    bool save(bool copy);
    void exportSvg();

    Session session;
    QJsonObject document;
    QJsonArray diagnostics;
    bool canUndo = false;
    bool canRedo = false;
    QJsonObject saved;
    QString path;
    Canvas *canvas;
    QPlainTextEdit *source;
    QTreeWidget *objects;
    QLabel *notice;
    QLabel *summary;
    QPushButton *applyButton;
    QPushButton *restore;
    QPushButton *fit;
    QPushButton *undo;
    QPushButton *redo;
    QPushButton *color;
    QPushButton *rename;
    QPushButton *exportButton;
};
