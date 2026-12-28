#pragma once

#include "source_editor.h"
#include <QHash>
#include <QJsonObject>
#include <QWidget>
#include <utility>

class QLabel;
class QPushButton;
class QTabWidget;
class QTreeWidget;
class QTreeWidgetItem;

class Inspector final : public QWidget {
    Q_OBJECT

public:
    explicit Inspector(QWidget *parent = nullptr);
    void updateScene(const QJsonObject &reply, bool newDocument);
    void select(qint64 id);
    qint64 selectedId() const;
    QString nameOf(qint64 id) const;
    QString objectTip(qint64 id) const;
    void locateSource();
    void rename();
    void changeColor(QColor color);
    void setDraft(bool draft);
    bool hasDraft() const { return draft; }
    void setBusy(bool busy);

    SourceEditor *const source;
    QPushButton *const apply;
    QPushButton *const restore;
    QPushButton *editName;
    QPushButton *custom;
    QPushButton *locate;

signals:
    void selectionChanged(qint64 id, const QList<qint64> &inputs);
    void hoverRequested(qint64 id);
    void contextRequested(qint64 id, QPoint globalPosition);
    void editRequested(const QJsonObject &command);

private:
    struct Object {
        QTreeWidgetItem *item;
        QString kind;
        QColor color;
        QList<qint64> inputs;
        QJsonValue measure;
        int line;
    };
    void buildProperties();
    void rebuild(const QJsonArray &rows, qint64 selection);
    bool eventFilter(QObject *watched, QEvent *event) override;
    void hover(qint64 id);
    static std::pair<QString, QString> formattedMeasure(const Object &object);
    void showSelection();
    void showMeasure(const Object &object);

    QHash<qint64, Object> byId;
    QHash<int, qint64> byLine;
    QTreeWidget *objects;
    QTabWidget *tabs;
    QWidget *properties;
    QLabel *symbol;
    QLabel *name;
    QLabel *type;
    QLabel *inputsLabel;
    QLabel *measureLabel;
    QLabel *measure;
    QLabel *empty;
    QList<QPushButton *> inputs;
    QList<QPushButton *> colors;
    qint64 hovered = 0;
    bool draft = false;
};
