#include "inspector.h"
#include "theme.h"
#include "tree_roles.h"

#include <QContextMenuEvent>
#include <QComboBox>
#include <QAction>
#include <QToolButton>
#include <QCursor>
#include <QHelpEvent>
#include <QJsonArray>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollBar>
#include <QSignalBlocker>
#include <QTabWidget>
#include <QToolTip>
#include <QTreeWidget>

#include <algorithm>
#include <utility>

using namespace InspectorDetail;

namespace {
QString groupKind(const QString &kind) {
    if (kind == "point" || kind == "expressionpoint" || kind == "pointon" || kind == "curveintersect" || kind == "levelintersect" || kind == "midpoint" || kind == "center" || kind == "intersect" || kind == "foot")
        return "points";
    if (kind == "circle" || kind == "incircle" || kind == "circumcircle")
        return "circles";
    if (kind == "line" || kind == "parallel" || kind == "perpendicular" || kind == "bisector" || kind == "linebisector" ||
        kind == "tangent" || kind == "tangentat" || kind == "leveltangent" || kind == "segment" || kind == "arrow")
        return "lines";
    if (kind == "triangle" || kind == "path" || kind == "closedpath" || kind == "region" || kind == "trim" || kind == "locus")
        return "shapes";
    if (kind == "angle" || kind == "rightangle" || kind == "ticks" || kind == "parallelmark")
        return "marks";
    if (kind == "formula" || kind == "text" || kind == "measure" || kind == "curvelabel")
        return "labels";
    if (kind == "axis" || kind == "legend")
        return "charts";
    if (kind == "scalar" || kind == "slider" || kind == "geometryvalue" || kind == "function" || kind == "coords" || kind == "plot" || kind == "parametric" || kind == "polar" || kind == "conic" || kind == "implicit")
        return "math";
    return "other";
}
}

QList<qint64> Inspector::selectedIds() const {
    QList<qint64> ids;
    // The selection model includes hidden descendants, unlike
    // QTreeWidget::selectedItems(). Query just selected rows so an ordinary
    // one-object drag does not scan a dense object list on every reply.
    const auto rows = objects->selectionModel()->selectedRows(0);
    ids.reserve(rows.size());
    for (const auto &row : rows) {
        const auto id = row.data(Qt::UserRole).toLongLong();
        if (id && byId.contains(id))
            ids.append(id);
    }
    std::ranges::sort(ids, [this](qint64 a, qint64 b) {
        const auto left = byId.constFind(a)->line;
        const auto right = byId.constFind(b)->line;
        return left == right ? a < b : left < right;
    });
    return ids;
}

QStringList Inspector::selectedNames() const {
    QStringList names;
    for (auto id : selectedIds())
        names.append(nameOf(id));
    return names;
}

qint64 Inspector::selectedId() const {
    const auto *current = objects->currentItem();
    if (const auto id = itemId(current); id && current->isSelected())
        return id;
    if (const auto primary = byId.constFind(lastPrimary);
        primary != byId.cend() && primary->item->isSelected())
        return lastPrimary;
    return selectedIds().value(0);
}

QSet<qint64> Inspector::motionAffected(const QList<qint64> &ids) const {
    // Match geometry translation: move each free point ancestor once. A
    // legend's swatch references affect appearance, not its position.
    QSet<qint64> upstreamSeen;
    QList<qint64> upstream(ids), roots;
    while (!upstream.isEmpty()) {
        const auto id = upstream.takeLast();
        if (upstreamSeen.contains(id))
            continue;
        upstreamSeen.insert(id);
        const auto row = byId.constFind(id);
        if (row == byId.cend())
            continue;
        if (row->kind == "point") {
            roots.append(id);
        } else if ((row->kind == "legend" || row->kind == "curvelabel")) {
            if (!row->inputs.isEmpty())
                upstream.append(row->inputs.front());
        } else {
            upstream.append(row->inputs);
        }
    }
    // A moving point can change every downstream construction, including
    // unselected objects. Traverse the cached reverse graph just once.
    QSet<qint64> affected(ids.begin(), ids.end()), downstreamSeen;
    while (!roots.isEmpty()) {
        const auto id = roots.takeLast();
        if (downstreamSeen.contains(id))
            continue;
        downstreamSeen.insert(id);
        affected.insert(id);
        const auto edges = directDependents.constFind(id);
        if (edges != directDependents.cend())
            roots.append(*edges);
    }
    return affected;
}

QString Inspector::arrangementIssue(int minimum) const {
    const auto ids = selectedIds();
    if (ids.size() < minimum)
        return minimum == 3 ? tr("Select at least three objects to distribute.")
                            : tr("Select at least two objects to align.");
    const bool labels = byId.constFind(ids.front())->isLabel();
    for (auto id : ids) {
        const auto &row = *byId.constFind(id);
        if (row.locked)
            return tr("Unlock all selected objects before arranging.");
        if (row.hidden || row.appearance["opacity"].toDouble(1.) == 0.)
            return tr("Arrange visible objects only.");
        if (row.measure.isNull() || row.measure.isUndefined())
            return tr("Arrange defined objects only.");
        const auto &kind = row.kind;
        if (kind == "line" || kind == "parallel" || kind == "perpendicular" ||
            kind == "bisector" || kind == "linebisector" || kind == "tangent" || kind=="tangentat" || kind=="leveltangent")
            return tr("Infinite lines cannot be arranged by finite bounds.");
        if (row.isLabel() != labels)
            return tr("Arrange geometry and annotations separately.");
    }
    if (labels)
        return {}; // Annotation offsets do not move their anchors.

    // Each finite geometry target must be independently translatable. Mark
    // ownership while traversing its dependency graph; reaching an ancestor
    // from two targets means they share free roots. This is linear in the
    // visited graph rather than computing a separate closure per selected row.
    QHash<qint64, qint64> owner;
    QList<QPair<qint64, qint64>> pending;
    for (auto id : ids)
        pending.append({id, id});
    while (!pending.isEmpty()) {
        const auto [id, target] = pending.takeLast();
        const auto previous = owner.constFind(id);
        if (previous != owner.cend()) {
            if (*previous != target)
                return tr("Selected geometry shares construction points and cannot be arranged independently.");
            continue;
        }
        owner.insert(id, target);
        const auto row = byId.constFind(id);
        if (row == byId.cend())
            continue;
        if (row->locked)
            return tr("Unlock the construction inputs before arranging.");
        if (row->kind == "expressionpoint" || row->kind == "geometryvalue" || row->numerical["curveOperationInfo"].isObject())
            return tr("Expression-dependent geometry cannot be translated or arranged rigidly.");
        for (auto input : row->inputs)
            pending.append({input, target});
    }
    return {};
}

bool Inspector::selectedIsPoint() const {
    const auto ids = selectedIds();
    return !ids.isEmpty() && std::ranges::all_of(ids, [this](qint64 id) {
        return byId.constFind(id)->isPoint();
    });
}

bool Inspector::selectedCanMeasure() const {
    const auto ids = selectedIds();
    const auto row = byId.constFind(selectedId());
    return ids.size() == 1 && row != byId.cend() && row->kind != "measure" &&
        row->appearance["quantity"].isString();
}

bool Inspector::selectedHasRenderable() const {
    const auto ids = selectedIds();
    return !ids.isEmpty() && std::ranges::all_of(ids, [this](qint64 id) {
        return byId.value(id).renderable();
    });
}

QString Inspector::translationIssue(const QList<qint64> &ids) const {
    // The engine authorizes translations. This preflight runs once on press,
    // never per frame: arbitrary expression points are not rigidly movable.
    QSet<qint64> seen;
    QList<qint64> pending(ids);
    while (!pending.isEmpty()) {
        const auto id = pending.takeLast();
        if (seen.contains(id)) continue;
        seen.insert(id);
        const auto row = byId.constFind(id);
        if (row == byId.cend()) continue;
        if (row->kind == "expressionpoint" || row->kind == "geometryvalue" || row->numerical["curveOperationInfo"].isObject())
            return tr("Expression-dependent geometry cannot be translated or arranged rigidly.");
        if (row->kind == "legend" || row->kind == "curvelabel") {
            if (!row->inputs.isEmpty()) pending.append(row->inputs.front());
        } else pending.append(row->inputs);
    }
    return {};
}

QStringList Inspector::functionNames() const {
    QStringList names;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->kind == "function") names.append(nameOf(it.key()));
    names.sort();
    return names;
}

QStringList Inspector::valueNames() const {
    QStringList names;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->kind == "scalar" || it->kind == "slider" || it->kind == "geometryvalue")
            names.append(nameOf(it.key()));
    names.sort();
    return names;
}

QMap<QString, QStringList> Inspector::geometryQueries() const {
    QMap<QString, QStringList> result;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it) {
        QStringList queries;
        for (const auto &query : it->numerical["numericQueries"].toArray())
            queries.append(query.toString());
        if (!queries.isEmpty()) result.insert(nameOf(it.key()), queries);
    }
    return result;
}

QStringList Inspector::freePointNames() const {
    QStringList names;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->kind == "point")
            names.append(nameOf(it.key()));
    names.sort();
    return names;
}

QStringList Inspector::pointNames() const {
    QStringList names;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->isPoint())
            names.append(nameOf(it.key()));
    names.sort();
    return names;
}

QMap<QString, QJsonObject> Inspector::coordinateSystems() const {
    QMap<QString, QJsonObject> result;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->kind == "coords")
            result.insert(nameOf(it.key()), it->numerical["coord"].toObject());
    return result;
}

QStringList Inspector::regionBoundaryNames() const {
    QStringList names;
    for(auto it=byId.cbegin();it!=byId.cend();++it)
        if(it->kind=="region"||it->kind=="closedpath"||it->kind=="triangle"||it->kind=="circle"||it->kind=="incircle"||it->kind=="circumcircle")
            names.append(nameOf(it.key()));
    names.sort();return names;
}

QStringList Inspector::parameterCurveNames() const {
    QStringList names;
    const QStringList kinds{"plot","parametric","polar","path","closedpath","conic","circle","incircle","circumcircle","line","segment","arrow","parallel","perpendicular","bisector","linebisector","tangent","tangentat","leveltangent","trim"};
    for(auto it=byId.cbegin();it!=byId.cend();++it)if(kinds.contains(it->kind)) names<<nameOf(it.key());
    names.sort();return names;
}
QStringList Inspector::levelCurveNames() const {
    QStringList names;for(auto it=byId.cbegin();it!=byId.cend();++it)if(it->kind=="implicit"||it->kind=="conic")names<<nameOf(it.key());
    names.sort();return names;
}
QStringList Inspector::sliderNames() const {
    QStringList names;for(auto it=byId.cbegin();it!=byId.cend();++it)if(it->kind=="slider")names<<nameOf(it.key());
    names.sort();return names;
}

QStringList Inspector::curveNames() const {
    QStringList names;
    for (auto it = byId.cbegin(); it != byId.cend(); ++it)
        if (it->kind == "plot" || it->kind == "parametric" || it->kind == "polar" || it->kind == "conic" || it->kind == "implicit")
            names.append(nameOf(it.key()));
    names.sort();
    return names;
}

QString Inspector::kindOf(qint64 id) const { return byId.value(id).kind; }
QList<qint64> Inspector::inputsOf(qint64 id) const {return byId.value(id).inputs;}
bool Inspector::isPointId(qint64 id) const {return byId.contains(id)&&byId.value(id).isPoint();}
bool Inspector::isHelper(qint64 id) const {return byId.contains(id)&&byId.value(id).autoHelper;}
void Inspector::setSelectionActions(const QList<QAction*> &actions){
    for(int i=0;i<quickActions.size();++i){
        auto *button=quickActions[i];
        if(i<actions.size()){
            button->setDefaultAction(actions[i]);
            button->setText(actions[i]->property("shortText").toString());
            button->setVisible(true);
        }else{button->setDefaultAction(nullptr);button->hide();}
    }
    selectionActions->setVisible(!actions.isEmpty());
}
QString Inspector::nameOf(qint64 id) const {
    auto *item = byId.value(id).item;
    return item ? item->text(0) : QString();
}

void Inspector::locateSource() {
    const int line = byId.value(selectedId()).line;
    if (!line || draft || source->isReadOnly())
        return;
    tabs->setCurrentIndex(1);
    source->locateDeclaration(line);
}

void Inspector::hover(qint64 id) {
    if (hovered == id)
        return;
    if (hovered)
        QToolTip::hideText();
    hovered = id;
    emit hoverRequested(id);
}

bool Inspector::eventFilter(QObject *watched, QEvent *event) {
    if (sliderEvent(watched, event)) return true;
    auto *view = objects->viewport();
    if (event->type() == QEvent::Leave || event->type() == QEvent::Hide || event->type() == QEvent::EnabledChange) {
        hover(0);
        if (watched == view) {
            pressedEye = 0;
            pressedGroup.clear();
            view->unsetCursor();
        }
    }
    if (draft || source->isReadOnly() || !isEnabled())
        return false;
    if (watched == objects || watched == view) {
        if (event->type() == QEvent::ContextMenu) {
            const auto *menu = static_cast<QContextMenuEvent *>(event);
            const bool keyboard = menu->reason() == QContextMenuEvent::Keyboard;
            auto pos = watched == view ? menu->pos() : view->mapFrom(objects, menu->pos());
            auto *item = keyboard ? objects->currentItem() : objects->itemAt(pos);
            if (keyboard) {
                if (item)
                    objects->scrollToItem(item);
                pos = item ? objects->visualItemRect(item).center() : view->rect().center();
            }
            hover(0);
            if (item && !item->data(0, groupKeyRole).toString().isEmpty())
                return true;
            emit contextRequested(itemId(item), view->mapToGlobal(pos));
            return true;
        }
        if (watched != view)
            return false;
        // Selection can resize the properties above the list. Defer it until release.
        if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonRelease ||
            event->type() == QEvent::MouseButtonDblClick) {
            const auto *mouse = static_cast<QMouseEvent *>(event);
            const auto pos = mouse->position().toPoint();
            if (event->type() == QEvent::MouseButtonPress && mouse->button() == Qt::RightButton)
                return true;
            if (mouse->button() == Qt::LeftButton) {
                auto *item = objects->itemAt(pos);
                const auto key = item ? item->data(0, groupKeyRole).toString() : QString();
                // The entire group header is a disclosure control, never an object.
                if (event->type() == QEvent::MouseButtonPress && !key.isEmpty()) {
                    pressedGroup = key;
                    objects->setFocus(Qt::MouseFocusReason);
                    return true;
                }
                if (event->type() == QEvent::MouseButtonRelease &&
                    (!pressedGroup.isEmpty() || !key.isEmpty())) {
                    if (std::exchange(pressedGroup, QString()) == key && item)
                        item->setExpanded(!item->isExpanded());
                    return true;
                }
                if (event->type() == QEvent::MouseButtonDblClick && !key.isEmpty())
                    return true;
                const auto eye = objects->columnAt(pos.x()) == eyeColumn ? itemId(item) : 0;
                if (event->type() == QEvent::MouseButtonPress && eye) {
                    pressedEye = eye;
                    return true;
                }
                if (event->type() == QEvent::MouseButtonRelease && pressedEye) {
                    if (std::exchange(pressedEye, 0) == eye) {
                        // A row eye controls that row, not the bulk selection.
                        if (!selectedIds().contains(eye))
                            select(eye);
                        const auto &row = *byId.constFind(eye);
                        if (!row.renderable()) return true;
                        emit editRequested({{"op", "visibility"}, {"name", nameOf(eye)},
                                           {"visible", row.hidden}});
                    }
                    return true;
                }
            }
        }
        if (event->type() == QEvent::Enter || event->type() == QEvent::MouseMove) {
            const auto pos = event->type() == QEvent::Enter ? view->mapFromGlobal(QCursor::pos())
                : static_cast<QMouseEvent *>(event)->position().toPoint();
            const auto id = itemId(objects->itemAt(pos));
            const auto *item = objects->itemAt(pos);
            if ((id && objects->columnAt(pos.x()) == eyeColumn) ||
                (item && !item->data(0, groupKeyRole).toString().isEmpty()))
                view->setCursor(Qt::PointingHandCursor);
            else
                view->unsetCursor();
            hover(id);
        }
        if (event->type() == QEvent::ToolTip) {
            const auto *help = static_cast<QHelpEvent *>(event);
            const auto *item = objects->itemAt(help->pos());
            const auto column = objects->columnAt(help->pos().x());
            const auto tip = item && (column == eyeColumn || column == diagnosticColumn)
                ? item->data(column, Qt::AccessibleTextRole).toString() : objectTip(itemId(item));
            QToolTip::showText(help->globalPos(), tip, view);
            if (tip.isEmpty())
                event->ignore();
            return true;
        }
    } else if (event->type() == QEvent::Enter) {
        const auto index = inputs.indexOf(static_cast<QPushButton *>(watched));
        hover(byId.value(selectedId()).inputs.value(index));
    }
    return false;
}

void Inspector::select(qint64 id) {
    selectMany(id ? QList<qint64>{id} : QList<qint64>{}, id);
}

void Inspector::restoreSelection(const QList<qint64> &ids, qint64 primary) {
    // Caller blocks the tree's signals. Select model rows directly: using
    // setCurrentItem for each object would scroll/expand the entire tree.
    auto *model = objects->selectionModel();
    model->clearSelection();
    qint64 first = 0;
    for (auto id : ids) {
        const auto row = byId.constFind(id);
        if (row == byId.cend())
            continue;
        if (!first)
            first = id;
        row->item->setSelected(true);
    }
    auto *item = byId.value(primary).item;
    if (!item || !item->isSelected())
        item = byId.value(first).item;
    objects->setCurrentItem(item, 0, QItemSelectionModel::NoUpdate);
    lastPrimary = itemId(item);
}

void Inspector::selectMany(const QList<qint64> &ids, qint64 primary) {
    const auto previous = selectedIds();
    const QSet<qint64> alreadySelected(previous.begin(), previous.end());
    QList<qint64> valid;
    QSet<qint64> seen;
    for (auto id : ids) {
        if (!byId.contains(id) || seen.contains(id))
            continue;
        seen.insert(id);
        valid.append(id);
    }
    if (!valid.contains(primary))
        primary = valid.value(0);
    // Reveal the primary and newly added objects, not previously selected
    // secondary groups that the user intentionally folded.
    QList<qint64> reveal;
    bool filteredOut = false;
    for (auto id : valid) {
        if (id != primary && alreadySelected.contains(id))
            continue;
        auto *item = byId.constFind(id)->item;
        reveal.append(id);
        filteredOut |= item->isHidden() || item->parent()->isHidden();
    }
    if (filteredOut) {
        objectSearch->clear();
        objectFilter->setCurrentIndex(0);
    }
    {
        const QSignalBlocker block(objects);
        restoreSelection(valid, primary);
    }
    for (auto id : reveal) {
        auto *group = byId.constFind(id)->item->parent();
        group->setExpanded(true);
        (activeFilter.isEmpty() ? groupExpanded : filteredExpanded)
            .insert(group->data(0, groupKeyRole).toString(), true);
    }
    showSelection();
    // Showing properties can reduce the tree's viewport height. Scroll
    // using the final layout, otherwise a newly selected last row is hidden.
    layout()->activate();
    if (auto *item = byId.value(primary).item)
        objects->scrollToItem(item);
}

void Inspector::filterObjects() {
    hover(0);
    const QSignalBlocker block(objects);
    const auto query = objectSearch->text().trimmed();
    if (query != activeFilter) {
        filteredExpanded.clear();
        activeFilter = query;
    }
    int total = 0;
    int visible = 0;
    for (int i = 0; i < objects->topLevelItemCount(); ++i) {
        auto *group = objects->topLevelItem(i);
        const auto title = group->data(0, groupTitleRole).toString();
        const bool groupMatches = title.contains(query, Qt::CaseInsensitive) ||
            group->data(0, groupKeyRole).toString().contains(query, Qt::CaseInsensitive);
        int matching = 0;
        for (int j = 0; j < group->childCount(); ++j) {
            auto *item = group->child(j);
            const auto kind = byId.value(itemId(item)).kind;
            const bool roleMatches = objectFilter->currentIndex()==0 || (objectFilter->currentIndex()==1)==byId.value(itemId(item)).autoHelper;
            const bool matches = roleMatches && (query.isEmpty() || groupMatches ||
                item->text(0).contains(query, Qt::CaseInsensitive) ||
                item->text(1).contains(query, Qt::CaseInsensitive) ||
                kind.contains(query, Qt::CaseInsensitive));
            item->setHidden(!matches);
            matching += matches;
        }
        const auto count = group->childCount();
        total += count;
        visible += matching;
        group->setHidden(matching == 0);
        group->setText(0, matching == count ? tr("%1 (%2)").arg(title).arg(count)
                                             : tr("%1 (%2/%3)").arg(title).arg(matching).arg(count));
        const auto key = group->data(0, groupKeyRole).toString();
        group->setExpanded(query.isEmpty() ? groupExpanded.value(key, true)
                                           : matching > 0 && filteredExpanded.value(key, true));
    }
    objects->setVisible(visible > 0);
    empty->setVisible(visible == 0);
    empty->setText(total && !visible ? tr("No matching objects.")
                                     : tr("Place a point on the canvas or enter a construction in Source."));
}

void Inspector::expandGroups(bool expanded) {
    hover(0);
    const QSignalBlocker block(objects);
    for (int i = 0; i < objects->topLevelItemCount(); ++i) {
        auto *group = objects->topLevelItem(i);
        if (!group->isHidden()) {
            group->setExpanded(expanded);
            (activeFilter.isEmpty() ? groupExpanded : filteredExpanded)
                .insert(group->data(0, groupKeyRole).toString(), expanded);
        }
    }
}

QHash<QString, QString> Inspector::kindLabels() {
    return {
        {"point", tr("Free point")}, {"pointon",tr("Point on curve")},{"curveintersect",tr("Curve intersection")},{"levelintersect",tr("Implicit intersection")},{"tangentat",tr("Curve tangent")},{"leveltangent",tr("Implicit tangent")},{"trim",tr("Trimmed curve")},{"locus",tr("Trajectory")}, {"triangle", tr("Triangle")}, {"path",tr("Open path")}, {"closedpath",tr("Closed path")}, {"region",tr("Region")}, {"midpoint", tr("Midpoint")}, {"center", tr("Circle center")},
        {"circle", tr("Circle")}, {"segment", tr("Segment")}, {"incircle", tr("Incircle")},
        {"circumcircle", tr("Circumcircle")}, {"arrow", tr("Arrow")}, {"formula", tr("Formula")},
        {"text", tr("Text")}, {"line", tr("Line")}, {"intersect", tr("Intersection")},
        {"axis", tr("Axis")}, {"legend", tr("Legend")}, {"measure", tr("Measurement")},
        {"foot", tr("Foot of perpendicular")}, {"parallel", tr("Parallel line")},
        {"perpendicular", tr("Perpendicular line")}, {"bisector", tr("Angle bisector")}, {"linebisector", tr("Line angle bisector")},
        {"tangent", tr("Tangent")}, {"angle", tr("Angle")}, {"rightangle", tr("Right angle")},
        {"ticks", tr("Tick marks")}, {"parallelmark", tr("Parallel marks")},
        {"scalar", tr("Scalar")}, {"geometryvalue", tr("Geometry value")}, {"expressionpoint", tr("Expression point")}, {"function", tr("Named function")}, {"coords", tr("Coordinate system")}, {"plot", tr("Function plot")}, {"slider", tr("Slider")},
        {"parametric", tr("Parametric curve")}, {"polar", tr("Polar curve")}, {"conic",tr("Conic")}, {"implicit",tr("Implicit curve")}, {"curvelabel", tr("Expression label")}
    };
}

QHash<QString, QString> Inspector::groupTitles() {
    return {
        {"helpers", tr("Automatic helpers")}, {"points", tr("Points")}, {"lines", tr("Lines and edges")}, {"circles", tr("Circles")},
        {"shapes", tr("Shapes")}, {"marks", tr("Marks")}, {"labels", tr("Labels")},
        {"charts", tr("Charts")}, {"math", tr("Math objects")}, {"other", tr("Other")}
    };
}

void Inspector::rebuild(const QJsonArray &rows, const QList<qint64> &selection, qint64 primary, bool newDocument) {
    hover(0);
    pressedEye = 0;
    pressedGroup.clear();
    objects->viewport()->unsetCursor();
    const QSignalBlocker block(objects);
    const int scroll = objects->verticalScrollBar()->value();
    if (newDocument) {
        groupExpanded.clear();
        filteredExpanded.clear();
        activeFilter.clear();
        const QSignalBlocker searchBlock(objectSearch);
        objectSearch->clear();
        const QSignalBlocker filterBlock(objectFilter);objectFilter->setCurrentIndex(0);
    }
    objects->clear();
    byId.clear();
    byLine.clear();
    issuesById.clear();
    undefinedIds.clear();
    directDependents.clear();
    const auto labels = kindLabels();
    const auto titles = groupTitles();
    QHash<QString, QTreeWidgetItem *> groups;
    for (const auto &entry : rows) {
        const auto row = entry.toObject();
        const auto id = row["id"].toInteger();
        const auto kind = row["kind"].toString();
        const auto line = row["line"].toInt();
        const auto key = row["autoHelper"].toBool()?QString("helpers"):groupKind(kind);
        auto *group = groups.value(key);
        if (!group) {
            group = new QTreeWidgetItem(objects);
            group->setFirstColumnSpanned(true);
            group->setFlags(Qt::ItemIsEnabled);
            group->setData(0, groupKeyRole, key);
            group->setData(0, groupTitleRole, titles.value(key));
            QFont heading = objects->font();
            heading.setBold(true);
            group->setFont(0, heading);
            group->setForeground(0, Theme::colors().groupText);
            group->setBackground(0, Theme::colors().groupBackground);
            groups.insert(key, group);
            if (!groupExpanded.contains(key))
                groupExpanded.insert(key, key!="helpers" && rows.size() <= 40);
        }
        auto *item = new QTreeWidgetItem(group, {row["name"].toString(), labels.value(kind, kind)});
        item->setData(0, Qt::UserRole, id);
        QList<qint64> refs;
        for (const auto &input : row["inputs"].toArray()) {
            const auto reference = input.toInteger();
            refs.append(reference);
            directDependents[reference].append(id);
        }
        QJsonObject numerical;
        for (const auto numericKey : {"value", "expression", "coord", "plot", "slider", "curveLabel",
                               "geometryValue", "pointExpression", "function", "numericQueries", "pathInfo", "regionInfo", "curveOperationInfo"})
            if (row.contains(numericKey)) numerical.insert(numericKey, row[numericKey]);
        auto object = byId.insert(id, Object{item, kind, refs, row["measure"], row["display"].toString(), line, {},
                                            std::move(numerical)});
        updateAppearance(*object, row);
        byLine.insert(line, id);
    }
    // QTreeWidget expands ancestors when restoring its current item.
    // Apply the saved folding/search state afterwards, without losing selection.
    restoreSelection(selection, primary);
    filterObjects();
    objects->doItemsLayout();
    objects->verticalScrollBar()->setValue(newDocument ? 0 : scroll);
}

void Inspector::regroupHelpers(){
    const auto selection=selectedIds();const auto primary=selectedId();
    const QSignalBlocker block(objects);
    QTreeWidgetItem *points=nullptr,*helpers=nullptr;
    for(int i=0;i<objects->topLevelItemCount();++i){auto *g=objects->topLevelItem(i);const auto key=g->data(0,groupKeyRole).toString();if(key=="points")points=g;else if(key=="helpers")helpers=g;}
    auto ensure=[&](QTreeWidgetItem *&group,const QString &key){
        if(group)return;
        group=new QTreeWidgetItem(objects);group->setFirstColumnSpanned(true);group->setFlags(Qt::ItemIsEnabled);
        group->setData(0,groupKeyRole,key);group->setData(0,groupTitleRole,groupTitles().value(key));
        auto font=objects->font();font.setBold(true);group->setFont(0,font);group->setForeground(0,Theme::colors().groupText);group->setBackground(0,Theme::colors().groupBackground);
        if(!groupExpanded.contains(key))groupExpanded[key]=key!="helpers";
    };
    QList<qint64> moved;
    for(auto it=byId.begin();it!=byId.end();++it){
        if(it->kind!="point")continue;
        auto *old=it->item->parent();const auto key=old->data(0,groupKeyRole).toString();
        if((key=="helpers")==it->autoHelper)continue;
        auto *&target=it->autoHelper?helpers:points;
        ensure(target,it->autoHelper?"helpers":"points");
        auto *item=old->takeChild(old->indexOfChild(it->item));
        int pos=0;while(pos<target->childCount()&&byId.value(itemId(target->child(pos))).line<it->line)++pos;
        target->insertChild(pos,item);moved.append(it.key());
    }
    for(auto *g:{points,helpers})if(g&&!g->childCount())delete objects->takeTopLevelItem(objects->indexOfTopLevelItem(g));
    if(!moved.isEmpty()){
        restoreSelection(selection,primary);
        if(moved.contains(primary)){
            objectFilter->setCurrentIndex(0);
            groupExpanded[byId.value(primary).item->parent()->data(0,groupKeyRole).toString()]=true;
        }
    }
    filterObjects();
}
