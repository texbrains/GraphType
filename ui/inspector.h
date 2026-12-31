#pragma once

#include "editor/source_editor.h"
#include <QHash>
#include <QIcon>
#include <QJsonObject>
#include <QWidget>
#include <utility>

class QCheckBox;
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
    bool selectedIsPoint() const;
    QString nameOf(qint64 id) const;
    QString objectTip(qint64 id) const;
    void locateSource();
    void rename();
    void changeColor(QColor color);
    void editStyle();
    void setDraft(bool draft);
    bool hasDraft() const { return draft; }
    void setBusy(bool busy);

    SourceEditor *const source;
    QTreeWidget *objects;
    QPushButton *const apply;
    QPushButton *const restore;
    QPushButton *editName;
    QPushButton *custom;
    QPushButton *editStyleButton;
    QPushButton *locate;
    QCheckBox *visibleCheck;
    QCheckBox *pointLabelCheck;
    QCheckBox *lockedCheck;

signals:
    void selectionChanged(qint64 id, const QList<qint64> &inputs);
    void hoverRequested(qint64 id);
    void contextRequested(qint64 id, QPoint globalPosition);
    void editRequested(const QJsonObject &command);

private:
    struct Object {
        QTreeWidgetItem *item;
        QString kind;
        QList<qint64> inputs;
        QJsonValue measure;
        int line;
        QJsonObject appearance;
        bool hidden = false;
        bool labelHidden = false;
        bool locked = false;
        bool manual = false;

        bool isLabel() const { return kind == "formula" || kind == "text" || kind == "legend"; }
        bool isPoint() const {
            return kind == "point" || kind == "midpoint" || kind == "intersect" || kind == "foot";
        }
        QColor color() const { return QColor(appearance.value("color").toString()); }
    };
    void buildProperties();
    void updateAppearance(Object &object, const QJsonObject &item);
    void rebuild(const QJsonArray &rows, qint64 selection);
    bool eventFilter(QObject *watched, QEvent *event) override;
    void hover(qint64 id);
    static std::pair<QString, QString> formattedMeasure(const Object &object);
    void showSelection();
    void showMeasure(const Object &object);

    const QIcon visibleIcon, hiddenIcon, lockIcon;
    QHash<qint64, Object> byId;
    QHash<int, qint64> byLine;
    QTabWidget *tabs;
    QWidget *properties;
    QLabel *symbol;
    QLabel *name;
    QLabel *type;
    QLabel *inputsLabel;
    QPushButton *series;
    QLabel *measureLabel;
    QLabel *measure;
    QLabel *empty;
    QList<QPushButton *> inputs;
    QList<QPushButton *> colors;
    qint64 hovered = 0;
    qint64 pressedEye = 0;
    bool draft = false;
};
