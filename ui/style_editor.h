#pragma once

#include <QDialog>
#include <QJsonObject>
#include <QHash>
#include <QSet>

class QCheckBox;
class QFormLayout;
class QPushButton;

class StyleEditor final : public QDialog {
    Q_OBJECT

public:
    StyleEditor(const QString &name, const QString &kind, const QJsonObject &style, QWidget *parent,
                QSet<QString> allowedKeys = {}, QSet<QString> mixedKeys = {}, bool batch = false);

signals:
    void editRequested(const QJsonObject &command);

private:
    void addColor(const QString &title, const QString &key, const QString &initial);
    void setField(const QString &key, const QJsonValue &value, const QJsonValue &initial);

    QFormLayout *form;
    QPushButton *apply;
    QJsonObject changes;
    QSet<QString> allowedKeys;
    QSet<QString> mixedKeys;
    QHash<QString, QCheckBox *> mixedChecks;
    bool batch = false;
    bool ready = false;
    void updateApply();
};
