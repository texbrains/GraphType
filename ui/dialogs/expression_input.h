#pragma once

#include <QComboBox>
#include <QCoreApplication>
#include <QHBoxLayout>
#include <QLineEdit>
#include <QStringList>

// Reference insertion is deliberately lexical only. The engine validates,
// evaluates and tracks the resulting expression.
namespace ExpressionInput {
inline void setFunctionArgument(QLineEdit *edit, const QString &argument) {
    auto *values = edit->parentWidget()->findChild<QComboBox *>(edit->objectName() + "Value");
    if (!values) return;
    for (int i = 0; i < values->count(); ++i) {
        const auto function = values->itemData(i, Qt::UserRole + 1).toString();
        if (function.isEmpty()) continue;
        const auto call = function + "(" + argument + ")";
        values->setItemText(i, call);
        values->setItemData(i, call);
    }
}

inline QWidget *withValues(QLineEdit *edit, const QStringList &names,
                           const QStringList &functions = {}, const QString &argument = "0") {
    auto *widget = new QWidget;
    auto *row = new QHBoxLayout(widget);
    row->setContentsMargins(0, 0, 0, 0);
    row->addWidget(edit, 1);
    auto *values = new QComboBox;
    values->setObjectName(edit->objectName() + "Value");
    values->setAccessibleName(QCoreApplication::translate("ExpressionInput", "Insert named value or function"));
    values->addItem(QCoreApplication::translate("ExpressionInput", "Insert reference"), QString());
    for (const auto &name : names)
        values->addItem(name, name);
    for (const auto &function : functions) {
        const auto call = function + "(" + argument + ")";
        values->addItem(call, call);
        values->setItemData(values->count() - 1, function, Qt::UserRole + 1);
    }
    values->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    values->setMinimumContentsLength(10);
    values->setMaximumWidth(165);
    values->setEnabled(!names.isEmpty() || !functions.isEmpty());
    QObject::connect(values, &QComboBox::activated, widget, [values, edit](int index) {
        const auto name = values->itemData(index).toString();
        if (!name.isEmpty()) {
            const auto function = values->itemData(index, Qt::UserRole + 1).toString();
            const int start = edit->hasSelectedText() ? edit->selectionStart() : edit->cursorPosition();
            edit->insert(name);
            edit->setFocus();
            if (!function.isEmpty())
                edit->setSelection(start + function.size() + 1, name.size() - function.size() - 2);
        }
        values->setCurrentIndex(0);
    });
    row->addWidget(values);
    return widget;
}
}
