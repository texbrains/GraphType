#pragma once

#include <QTreeWidgetItem>

namespace InspectorDetail {
constexpr int eyeColumn = 2;
constexpr int diagnosticColumn = 3;
constexpr int groupKeyRole = Qt::UserRole + 1;
constexpr int groupTitleRole = Qt::UserRole + 2;

inline qint64 itemId(const QTreeWidgetItem *item) {
    return item ? item->data(0, Qt::UserRole).toLongLong() : 0;
}
}
