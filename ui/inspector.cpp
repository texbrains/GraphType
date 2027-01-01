#include "inspector.h"
#include "icons/icons.h"
#include "style_editor.h"

#include <QCheckBox>
#include <QColorDialog>
#include <QContextMenuEvent>
#include <QCursor>
#include <QHeaderView>
#include <QHelpEvent>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollBar>
#include <QShortcut>
#include <QSet>
#include <algorithm>
#include <QTabWidget>
#include <QToolTip>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>

namespace {
constexpr int eyeColumn = 2;
constexpr int groupKeyRole = Qt::UserRole + 1;
constexpr int groupTitleRole = Qt::UserRole + 2;

QString groupKind(const QString &kind) {
    if (kind == "point" || kind == "midpoint" || kind == "intersect" || kind == "foot")
        return "points";
    if (kind == "circle" || kind == "incircle" || kind == "circumcircle")
        return "circles";
    if (kind == "line" || kind == "parallel" || kind == "perpendicular" || kind == "bisector" || kind == "linebisector" ||
        kind == "tangent" || kind == "segment" || kind == "arrow")
        return "lines";
    if (kind == "triangle")
        return "shapes";
    if (kind == "angle" || kind == "rightangle" || kind == "ticks" || kind == "parallelmark")
        return "marks";
    if (kind == "formula" || kind == "text" || kind == "measure")
        return "labels";
    if (kind == "axis" || kind == "legend")
        return "charts";
    if (kind == "scalar" || kind == "coords" || kind == "plot")
        return "math";
    return "other";
}

// Only the session reply commits a new check state. Clicking dispatches the command.
class ObjectCheckBox final : public QCheckBox {
public:
    using QCheckBox::QCheckBox;
private:
    void nextCheckState() override {}
};

qint64 itemId(const QTreeWidgetItem *item) {
    return item ? item->data(0, Qt::UserRole).toLongLong() : 0;
}

QLabel *label(const QString &text, const QString &role = {}) {
    auto *value = new QLabel(text);
    value->setObjectName(role);
    value->setTextFormat(Qt::PlainText);
    return value;
}

QPushButton *iconButton(Icons::Shape shape, const QString &id, const QString &title) {
    auto *button = new QPushButton;
    button->setObjectName(id);
    button->setIcon(Icons::get(shape));
    button->setIconSize({17, 17});
    button->setAccessibleName(title);
    button->setToolTip(title);
    button->setFixedSize(30, 30);
    return button;
}
}

Inspector::Inspector(QWidget *parent)
    : QWidget(parent), source(new SourceEditor), apply(new QPushButton(tr("Apply changes"))),
      restore(new QPushButton(tr("Revert source"))), visibleIcon(Icons::get(Icons::Visible)),
      hiddenIcon(Icons::get(Icons::Hidden)), lockIcon(Icons::get(Icons::Lock)) {
    setMinimumWidth(306);
    auto *side = new QVBoxLayout(this);
    side->setContentsMargins(0, 0, 0, 0);
    side->setSpacing(0);
    properties = new QWidget;
    properties->setObjectName("properties");
    buildProperties();
    side->addWidget(properties);
    tabs = new QTabWidget;
    tabs->setDocumentMode(true);
    tabs->setIconSize({17, 17});
    side->addWidget(tabs, 1);

    auto *list = new QWidget;
    auto *body = new QVBoxLayout(list);
    body->setContentsMargins(10, 10, 10, 10);
    body->setSpacing(4);
    objectSearch = new QLineEdit;
    objectSearch->setObjectName("objectSearch");
    objectSearch->setClearButtonEnabled(true);
    objectSearch->setPlaceholderText(tr("Search objects"));
    objectSearch->setAccessibleName(tr("Search objects"));
    body->addWidget(objectSearch);
    auto *groupActions = new QHBoxLayout;
    groupActions->setContentsMargins(0, 0, 0, 0);
    auto *expand = new QPushButton(tr("Expand all"));
    expand->setObjectName("expandObjectGroups");
    auto *collapse = new QPushButton(tr("Collapse all"));
    collapse->setObjectName("collapseObjectGroups");
    groupActions->addWidget(expand);
    groupActions->addWidget(collapse);
    groupActions->addStretch();
    body->addLayout(groupActions);
    connect(expand, &QPushButton::clicked, this, [this] { expandGroups(true); });
    connect(collapse, &QPushButton::clicked, this, [this] { expandGroups(false); });
    connect(objectSearch, &QLineEdit::textChanged, this, &Inspector::filterObjects);
    empty = label(tr("Place a point on the canvas or enter a construction in Source."), "empty");
    empty->setWordWrap(true);
    empty->setAlignment(Qt::AlignCenter);
    body->addWidget(empty, 1);
    objects = new QTreeWidget;
    objects->setColumnCount(3);
    objects->setHeaderHidden(true);
    objects->setObjectName("objectTree");
    objects->setRootIsDecorated(true);
    objects->setIndentation(16);
    objects->setItemsExpandable(true);
    objects->setSelectionMode(QAbstractItemView::ExtendedSelection);
    objects->setSelectionBehavior(QAbstractItemView::SelectRows);
    objects->setUniformRowHeights(true);
    objects->setIconSize({18, 18});
    objects->header()->setStretchLastSection(false);
    objects->header()->setMinimumSectionSize(34);
    objects->header()->setSectionResizeMode(0, QHeaderView::Stretch);
    objects->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
    objects->header()->setSectionResizeMode(eyeColumn, QHeaderView::Fixed);
    objects->setColumnWidth(eyeColumn, 36);
    objects->setAccessibleName(tr("Objects"));
    objects->setMouseTracking(true);
    objects->installEventFilter(this);
    objects->viewport()->installEventFilter(this);
    for (auto *link : inputs)
        link->installEventFilter(this);
    connect(objects->verticalScrollBar(), &QScrollBar::valueChanged, this, [this] { hover(0); });
    auto rememberGroup = [this](QTreeWidgetItem *group, bool expanded) {
        hover(0);
        const auto key = group->data(0, groupKeyRole).toString();
        if (!key.isEmpty())
            (activeFilter.isEmpty() ? groupExpanded : filteredExpanded).insert(key, expanded);
    };
    connect(objects, &QTreeWidget::itemExpanded, this, [rememberGroup](QTreeWidgetItem *group) {
        rememberGroup(group, true);
    });
    connect(objects, &QTreeWidget::itemCollapsed, this, [rememberGroup](QTreeWidgetItem *group) {
        rememberGroup(group, false);
    });
    body->addWidget(objects, 1);
    auto *clearSearch = new QShortcut(QKeySequence(Qt::Key_Escape), objectSearch);
    clearSearch->setContext(Qt::WidgetShortcut);
    connect(clearSearch, &QShortcut::activated, objectSearch, &QLineEdit::clear);
    connect(objectSearch, &QLineEdit::returnPressed, this, [this] {
        for (int i = 0; i < objects->topLevelItemCount(); ++i) {
            auto *group = objects->topLevelItem(i);
            if (group->isHidden())
                continue;
            for (int j = 0; j < group->childCount(); ++j) {
                auto *item = group->child(j);
                if (!item->isHidden()) {
                    select(itemId(item));
                    objects->setFocus();
                    return;
                }
            }
        }
    });
    tabs->addTab(list, Icons::get(Icons::Objects), tr("Objects"));

    auto *code = new QWidget;
    auto *editor = new QVBoxLayout(code);
    editor->setContentsMargins(0, 10, 0, 12);
    editor->setSpacing(8);
    auto *foldActions = new QHBoxLayout;
    foldActions->setContentsMargins(12, 0, 12, 0);
    auto *fold = new QPushButton(tr("Fold all"));
    fold->setObjectName("foldSource");
    auto *unfold = new QPushButton(tr("Unfold all"));
    unfold->setObjectName("unfoldSource");
    foldActions->addWidget(fold);
    foldActions->addWidget(unfold);
    foldActions->addStretch();
    editor->addLayout(foldActions);
    connect(fold, &QPushButton::clicked, source, &SourceEditor::foldAll);
    connect(unfold, &QPushButton::clicked, source, &SourceEditor::unfoldAll);
    source->setObjectName("source");
    source->setAccessibleName(tr("Drawing source"));
    source->setPlaceholderText("A = (0, 0)\nB = (4, 0)\nM = midpoint(A, B)\ns = segment(A, B)\nc = circle(M, A)");
    editor->addWidget(source, 1);
    auto *actions = new QHBoxLayout;
    actions->setContentsMargins(12, 0, 12, 0);
    restore->setObjectName("restore");
    apply->setObjectName("apply");
    actions->addWidget(restore);
    actions->addStretch();
    actions->addWidget(apply);
    editor->addLayout(actions);
    tabs->addTab(code, Icons::get(Icons::Code), tr("Source"));

    connect(objects, &QTreeWidget::currentItemChanged, this, &Inspector::showSelection);
    connect(objects, &QTreeWidget::itemSelectionChanged, this, &Inspector::showSelection);
    connect(source, &SourceEditor::lineActivated, this, [this](int line) {
        const auto id = byLine.value(line);
        if (!draft && !source->isReadOnly() && id && (id != selectedId() || selectedIds().size() > 1))
            select(id);
    });
}

void Inspector::buildProperties() {
    auto *group = new QVBoxLayout(properties);
    group->setContentsMargins(18, 16, 18, 16);
    group->setSpacing(10);
    auto *heading = new QHBoxLayout;
    symbol = label({});
    name = label({}, "objectName");
    name->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    type = label({}, "kind");
    editName = iconButton(Icons::Rename, "rename", tr("Rename object"));
    editName->setToolTip(tr("Update all references and keep the object's style."));
    heading->addWidget(symbol);
    heading->addWidget(name, 1);
    heading->addWidget(type);
    heading->addWidget(editName);
    auto *toggle = new QToolButton;
    toggle->setObjectName("toggleProperties");
    toggle->setFixedSize(30, 30);
    toggle->setArrowType(Qt::DownArrow);
    toggle->setAccessibleName(tr("Collapse properties"));
    toggle->setToolTip(toggle->accessibleName());
    heading->addWidget(toggle);
    group->addLayout(heading);
    propertyDetails = new QWidget;
    propertyDetails->setObjectName("propertyDetails");
    auto *details = new QVBoxLayout(propertyDetails);
    details->setContentsMargins(0, 0, 0, 0);
    details->setSpacing(10);
    group->addWidget(propertyDetails);
    connect(toggle, &QToolButton::clicked, this, [this, toggle] {
        const bool expand = propertyDetails->isHidden();
        propertyDetails->setVisible(expand);
        toggle->setArrowType(expand ? Qt::DownArrow : Qt::RightArrow);
        toggle->setAccessibleName(expand ? tr("Collapse properties") : tr("Expand properties"));
        toggle->setToolTip(toggle->accessibleName());
        hover(0);
    });

    auto *states = new QHBoxLayout;
    visibleCheck = new ObjectCheckBox(tr("Visible"));
    pointLabelCheck = new ObjectCheckBox(tr("Point name"));
    lockedCheck = new ObjectCheckBox(tr("Locked"));
    visibleCheck->setObjectName("visibility");
    pointLabelCheck->setObjectName("pointLabel");
    lockedCheck->setObjectName("lock");
    connect(visibleCheck, &QCheckBox::clicked, this, [this] {
        setSelectedVisibility(visibleCheck->checkState() != Qt::Checked);
    });
    connect(pointLabelCheck, &QCheckBox::clicked, this, [this] {
        setSelectedPointName(pointLabelCheck->checkState() != Qt::Checked);
    });
    connect(lockedCheck, &QCheckBox::clicked, this, [this] {
        setSelectedLock(lockedCheck->checkState() != Qt::Checked);
    });
    states->addWidget(visibleCheck);
    states->addStretch();
    states->addWidget(pointLabelCheck);
    states->addStretch();
    states->addWidget(lockedCheck);
    details->addLayout(states);

    auto *grid = new QGridLayout;
    grid->setHorizontalSpacing(14);
    grid->setVerticalSpacing(10);
    grid->setColumnStretch(1, 1);
    details->addLayout(grid);
    auto *palette = new QHBoxLayout;
    palette->setSpacing(1);
    colorTitle = label(tr("Color"), "key");
    grid->addWidget(colorTitle, 0, 0);
    grid->addLayout(palette, 0, 1);
    for (const auto &hex : {"#252d41", "#59657d", "#3565ed", "#8756c5", "#e36545", "#c63768"}) {
        const QColor color(hex);
        auto *button = new QPushButton;
        button->setObjectName("swatch");
        button->setFixedSize(27, 30);
        button->setIconSize({25, 25});
        button->setAccessibleName(tr("Set color to %1").arg(hex));
        button->setToolTip(hex);
        button->setProperty("shade", color);
        palette->addWidget(button);
        colors.append(button);
        connect(button, &QPushButton::clicked, this, [this, color] { changeColor(color); });
    }
    custom = iconButton(Icons::CustomColor, "color", tr("Custom color"));
    palette->addWidget(custom);
    palette->addStretch();

    inputsLabel = label({}, "key");
    grid->addWidget(inputsLabel, 1, 0);
    auto *links = new QHBoxLayout;
    links->setSpacing(6);
    for (int i = 0; i < 3; ++i) {
        auto *link = new QPushButton;
        link->setObjectName("input");
        link->setFixedHeight(28);
        connect(link, &QPushButton::clicked, this, [this, i] {
            select(byId.value(selectedId()).inputs.value(i));
        });
        links->addWidget(link);
        inputs.append(link);
    }
    series = new QPushButton;
    series->setObjectName("series");
    series->setFixedSize(126, 28);
    auto *menu = new QMenu(series);
    menu->setObjectName("legendSeries");
    series->setMenu(menu);
    connect(menu, &QMenu::aboutToShow, this, [this, menu] {
        menu->clear();
        const auto refs = byId.value(selectedId()).inputs;
        for (auto id : refs.sliced(1)) {
            auto *entry = menu->addAction(nameOf(id), this, [this, id] { select(id); });
            connect(entry, &QAction::hovered, this, [this, id] { hover(id); });
        }
    });
    connect(menu, &QMenu::aboutToHide, this, [this] { hover(0); });
    links->addWidget(series);
    links->addStretch(1);
    grid->addLayout(links, 1, 1);
    measureLabel = label({}, "key");
    measure = label({}, "measure");
    measure->setMinimumHeight(26);
    measure->setWordWrap(true);
    grid->addWidget(measureLabel, 2, 0);
    auto *reading = new QHBoxLayout;
    reading->addWidget(measure, 1);
    addMeasurement = new QPushButton(Icons::get(Icons::Measure), tr("Add label"));
    addMeasurement->setAccessibleName(tr("Add measurement label"));
    reading->addWidget(addMeasurement);
    grid->addLayout(reading, 2, 1);
    auto *actions = new QHBoxLayout;
    editStyleButton = new QPushButton(tr("Style…"));
    editStyleButton->setAccessibleName(tr("Edit object style"));
    editStyleButton->setStyleSheet(R"(
        QPushButton { background: #f4f6fa; color: #254fae; font-size: 13px; min-height: 21px; }
        QPushButton:hover { background: #e7eeff; }
        QPushButton:disabled { background: #f6f7f9; color: #8b92a0; }
    )");
    actions->addWidget(editStyleButton);
    locate = new QPushButton;
    locate->setObjectName("locate");
    locate->setIcon(Icons::get(Icons::Code));
    locate->setIconSize({17, 17});
    actions->addWidget(locate, 1);
    details->addLayout(actions);
    arrangeButton = new QPushButton(tr("Align and distribute"));
    arrangeButton->setObjectName("arrangeObjects");
    arrangeButton->setAccessibleName(arrangeButton->text());
    arrangeButton->setStyleSheet(R"(
        QPushButton { background: #f4f6fa; color: #254fae; font-size: 13px; min-height: 21px; }
        QPushButton:hover { background: #e7eeff; }
        QPushButton:disabled { background: #f6f7f9; color: #8b92a0; }
    )");
    arrangeButton->hide();
    details->addWidget(arrangeButton);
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
        } else if (row->kind == "legend") {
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
            kind == "bisector" || kind == "linebisector" || kind == "tangent")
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
    return std::ranges::any_of(selectedIds(), [this](qint64 id) {
        return byId.value(id).kind != "scalar";
    });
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

QString Inspector::objectTip(qint64 id) const {
    const auto row = byId.constFind(id);
    if (row == byId.cend())
        return {};
    const auto [key, value] = formattedMeasure(*row);
    auto tip = QString("%1  ·  %2\n%3   %4\n%5")
        .arg(row->item->text(0), row->item->text(1), key, value, tr("Line %1").arg(row->line));
    if (row->hidden)
        tip += "  ·  " + tr("Hidden");
    if (row->locked)
        tip += "  ·  " + tr("Locked");
    if (row->labelHidden)
        tip += "\n" + tr("Point name hidden");
    if (row->manual)
        tip += "\n" + tr("Manual label position");
    return tip;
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
            const auto tip = item && objects->columnAt(help->pos().x()) == eyeColumn
                ? item->data(eyeColumn, Qt::AccessibleTextRole).toString() : objectTip(itemId(item));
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
    if (filteredOut)
        objectSearch->clear();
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

void Inspector::emitEdits(const QJsonArray &edits, bool batch) {
    if (edits.isEmpty())
        return;
    if (batch)
        emit editRequested({{"op", "batch"}, {"edits", edits}});
    else
        emit editRequested(edits.first().toObject());
}

void Inspector::setSelectedVisibility(bool visible) {
    if (draft || source->isReadOnly())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->hidden == visible)
            edits.append(QJsonObject{{"op", "visibility"}, {"name", nameOf(id)}, {"visible", visible}});
    }
    emitEdits(edits, ids.size() > 1);
}

void Inspector::setSelectedLock(bool locked) {
    if (draft || source->isReadOnly())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->locked != locked)
            edits.append(QJsonObject{{"op", "lock"}, {"name", nameOf(id)}, {"locked", locked}});
    }
    emitEdits(edits, ids.size() > 1);
}

void Inspector::setSelectedPointName(bool visible) {
    if (draft || source->isReadOnly() || !selectedIsPoint())
        return;
    const auto ids = selectedIds();
    QJsonArray edits;
    for (auto id : ids) {
        if (byId.constFind(id)->labelHidden == visible)
            edits.append(QJsonObject{{"op", "pointlabel"}, {"name", nameOf(id)}, {"visible", visible}});
    }
    emitEdits(edits, ids.size() > 1);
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
            const bool matches = query.isEmpty() || groupMatches ||
                item->text(0).contains(query, Qt::CaseInsensitive) ||
                item->text(1).contains(query, Qt::CaseInsensitive) ||
                kind.contains(query, Qt::CaseInsensitive);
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

void Inspector::updateScene(const QJsonObject &reply, bool newDocument) {
    if (reply.contains("objects")) {
        rebuild(reply["objects"].toArray(), newDocument ? QList<qint64>{} : selectedIds(),
                newDocument ? 0 : selectedId(), newDocument);
        showSelection();
        return;
    }
    const auto displays = reply["displays"].toObject();
    for (auto it = displays.constBegin(); it != displays.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->display = it.value().toString();
    }
    const auto measurements = reply["measurements"].toObject();
    for (auto it = measurements.constBegin(); it != measurements.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->measure = it.value();
    }
    const auto numerical = reply["numericUpdates"].toObject();
    for (auto it = numerical.constBegin(); it != numerical.constEnd(); ++it) {
        auto row = byId.find(it.key().toLongLong());
        if (row != byId.end())
            row->numerical = it.value().toObject();
    }
    if (reply.contains("itemUpdates")) {
        const auto updates = reply["itemUpdates"].toObject();
        for (const auto value : updates) {
            const auto item = value.toObject();
            auto row = byId.find(item["id"].toInteger());
            if (row != byId.end())
                updateAppearance(*row, item);
        }
        showSelection();
        return;
    }
    if (!draft && reply.contains("textEdit"))
        source->setDeclarationLine(byId.value(selectedId()).line);
    if ((!measurements.isEmpty() || !displays.isEmpty() || !numerical.isEmpty()) && selectedIds().size() == 1) {
        if (auto row = byId.constFind(selectedId()); row != byId.cend())
            showMeasure(*row);
    }
}

void Inspector::updateAppearance(Object &row, const QJsonObject &item) {
    row.hidden = item["hidden"].toBool();
    row.locked = item["locked"].toBool();
    row.labelHidden = item["labelHidden"].toBool();
    row.manual = item["offset"].isArray();
    if (row.appearance.value("color") != item["color"])
        row.item->setIcon(0, Icons::object(row.kind, QColor(item["color"].toString())));
    // The defaults come from the declaration. Incremental edits carry just the saved fields.
    if (item.contains("defaultWidth")) {
        row.appearance.insert("defaultWidth", item["defaultWidth"]);
        row.appearance.insert("defaultFontSize", item["defaultFontSize"]);
        row.appearance.insert("defaultPointRadius", item["defaultPointRadius"]);
        row.appearance.insert("quantity", item["quantity"]);
    }
    for (auto key : {"color", "width", "dash", "fill", "opacity", "fillOpacity", "strokeOpacity", "arrow", "fontSize", "pointRadius", "precision", "unit"})
        row.appearance.insert(key, item[key]);
    row.item->setForeground(0, row.hidden ? QBrush(QColor("#858b98")) : QBrush());
    row.item->setForeground(1, QColor(row.hidden ? "#858b98" : "#656c79"));
    row.item->setIcon(1, row.locked ? lockIcon : QIcon());
    row.item->setIcon(eyeColumn, row.hidden ? hiddenIcon : visibleIcon);
    row.item->setData(eyeColumn, Qt::AccessibleTextRole, row.hidden ? tr("Show object") : tr("Hide object"));
}

QHash<QString, QString> Inspector::kindLabels() {
    return {
        {"point", tr("Free point")}, {"triangle", tr("Triangle")}, {"midpoint", tr("Midpoint")},
        {"circle", tr("Circle")}, {"segment", tr("Segment")}, {"incircle", tr("Incircle")},
        {"circumcircle", tr("Circumcircle")}, {"arrow", tr("Arrow")}, {"formula", tr("Formula")},
        {"text", tr("Text")}, {"line", tr("Line")}, {"intersect", tr("Intersection")},
        {"axis", tr("Axis")}, {"legend", tr("Legend")}, {"measure", tr("Measurement")},
        {"foot", tr("Foot of perpendicular")}, {"parallel", tr("Parallel line")},
        {"perpendicular", tr("Perpendicular line")}, {"bisector", tr("Angle bisector")}, {"linebisector", tr("Line angle bisector")},
        {"tangent", tr("Tangent")}, {"angle", tr("Angle")}, {"rightangle", tr("Right angle")},
        {"ticks", tr("Tick marks")}, {"parallelmark", tr("Parallel marks")},
        {"scalar", tr("Scalar")}, {"coords", tr("Coordinate system")}, {"plot", tr("Function plot")}
    };
}

QHash<QString, QString> Inspector::groupTitles() {
    return {
        {"points", tr("Points")}, {"lines", tr("Lines and edges")}, {"circles", tr("Circles")},
        {"shapes", tr("Shapes")}, {"marks", tr("Marks")}, {"labels", tr("Labels")},
        {"charts", tr("Charts")}, {"math", tr("Math objects")}, {"other", tr("Other")}
    };
}

void Inspector::retranslate() {
    apply->setText(tr("Apply changes"));
    restore->setText(tr("Revert source"));
    objectSearch->setPlaceholderText(tr("Search objects"));
    objectSearch->setAccessibleName(tr("Search objects"));
    objects->setAccessibleName(tr("Objects"));
    source->setAccessibleName(tr("Drawing source"));
    tabs->setTabText(0, tr("Objects"));
    tabs->setTabText(1, tr("Source"));
    findChild<QPushButton *>("expandObjectGroups")->setText(tr("Expand all"));
    findChild<QPushButton *>("collapseObjectGroups")->setText(tr("Collapse all"));
    findChild<QPushButton *>("foldSource")->setText(tr("Fold all"));
    findChild<QPushButton *>("unfoldSource")->setText(tr("Unfold all"));

    editName->setAccessibleName(tr("Rename object"));
    editName->setToolTip(tr("Update all references and keep the object's style."));
    auto *toggle = findChild<QToolButton *>("toggleProperties");
    toggle->setAccessibleName(propertyDetails->isHidden() ? tr("Expand properties") : tr("Collapse properties"));
    toggle->setToolTip(toggle->accessibleName());
    visibleCheck->setText(tr("Visible"));
    pointLabelCheck->setText(tr("Point name"));
    lockedCheck->setText(tr("Locked"));
    colorTitle->setText(tr("Color"));
    for (auto *button : colors)
        button->setAccessibleName(tr("Set color to %1").arg(button->property("shade").value<QColor>().name()));
    custom->setAccessibleName(tr("Custom color"));
    custom->setToolTip(custom->accessibleName());
    addMeasurement->setText(tr("Add label"));
    addMeasurement->setAccessibleName(tr("Add measurement label"));
    editStyleButton->setText(tr("Style…"));
    editStyleButton->setAccessibleName(tr("Edit object style"));
    arrangeButton->setText(tr("Align and distribute"));
    arrangeButton->setAccessibleName(arrangeButton->text());

    const int scroll = objects->verticalScrollBar()->value();
    const auto labels = kindLabels();
    const auto titles = groupTitles();
    {
        const QSignalBlocker block(objects);
        for (int i = 0; i < objects->topLevelItemCount(); ++i) {
            auto *group = objects->topLevelItem(i);
            group->setData(0, groupTitleRole, titles.value(group->data(0, groupKeyRole).toString()));
        }
        for (auto &object : byId) {
            object.item->setText(1, labels.value(object.kind, object.kind));
            object.item->setData(eyeColumn, Qt::AccessibleTextRole,
                                 object.hidden ? tr("Show object") : tr("Hide object"));
        }
        filterObjects();
        objects->doItemsLayout();
        objects->verticalScrollBar()->setValue(scroll);
    }
    showSelection();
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
    }
    objects->clear();
    byId.clear();
    byLine.clear();
    directDependents.clear();
    const auto labels = kindLabels();
    const auto titles = groupTitles();
    QHash<QString, QTreeWidgetItem *> groups;
    for (const auto &entry : rows) {
        const auto row = entry.toObject();
        const auto id = row["id"].toInteger();
        const auto kind = row["kind"].toString();
        const auto line = row["line"].toInt();
        const auto key = groupKind(kind);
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
            group->setForeground(0, QColor("#4b5569"));
            group->setBackground(0, QColor("#f4f6fa"));
            groups.insert(key, group);
            if (!groupExpanded.contains(key))
                groupExpanded.insert(key, rows.size() <= 40);
        }
        auto *item = new QTreeWidgetItem(group, {row["name"].toString(), labels.value(kind, kind)});
        item->setData(0, Qt::UserRole, id);
        QList<qint64> refs;
        for (const auto &input : row["inputs"].toArray()) {
            const auto reference = input.toInteger();
            refs.append(reference);
            directDependents[reference].append(id);
        }
        auto object = byId.insert(id, Object{item, kind, refs, row["measure"], row["display"].toString(), line, {},
            QJsonObject{{"value", row["value"]}, {"coord", row["coord"]}, {"plot", row["plot"]}}});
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

void Inspector::showSelection() {
    hover(0);
    const auto ids = selectedIds();
    const auto id = selectedId();
    lastPrimary = id;
    const auto row = byId.constFind(id);
    properties->setVisible(row != byId.cend());
    if (row == byId.cend()) {
        source->setDeclarationLine(0);
        emit selectionChanged(0, {});
        emit selectionSetChanged({}, 0, {});
        return;
    }

    const bool multi = ids.size() > 1;
    const auto text = row->item->text(0);
    name->setText(multi ? tr("%1 objects selected").arg(ids.size())
                        : name->fontMetrics().elidedText(text, Qt::ElideRight, 115));
    name->setToolTip(multi ? tr("Primary object: %1").arg(text) : text);
    symbol->setPixmap((multi ? Icons::get(Icons::Objects) : row->item->icon(0))
                          .pixmap({24, 24}, devicePixelRatioF()));
    type->setText(row->item->text(1));
    type->setVisible(!multi);
    editName->setVisible(!multi);
    arrangeButton->setVisible(multi);

    auto state = [&](QCheckBox *box, auto predicate) {
        int checked = 0;
        for (auto selected : ids)
            checked += predicate(*byId.constFind(selected));
        const bool mixed = checked > 0 && checked < ids.size();
        box->setTristate(mixed);
        box->setCheckState(mixed ? Qt::PartiallyChecked : checked ? Qt::Checked : Qt::Unchecked);
    };
    state(visibleCheck, [](const Object &object) { return !object.hidden; });
    state(lockedCheck, [](const Object &object) { return object.locked; });
    const bool points = selectedIsPoint();
    pointLabelCheck->setVisible(points);
    if (points)
        state(pointLabelCheck, [](const Object &object) { return !object.labelHidden; });
    addMeasurement->setVisible(selectedCanMeasure());

    const bool anyLocked = std::ranges::any_of(ids, [this](qint64 selected) {
        return byId.constFind(selected)->locked;
    });
    const bool renderable = selectedHasRenderable();
    const auto current = row->color();
    const bool commonColor = std::ranges::all_of(ids, [this, current](qint64 selected) {
        return byId.constFind(selected)->color() == current;
    });
    for (auto *button : colors) {
        const auto color = button->property("shade").value<QColor>();
        button->setEnabled(!anyLocked && renderable);
        button->setIcon(Icons::swatch(color, commonColor && color == current));
    }
    custom->setEnabled(!anyLocked && renderable);
    editStyleButton->setEnabled(!anyLocked && renderable);
    inputsLabel->setVisible(!multi && !row->inputs.isEmpty());
    const bool legend = !multi && row->kind == "legend";
    series->setVisible(legend);
    if (legend)
        series->setText(tr("Series (%1)").arg(row->inputs.size() - 1));
    inputsLabel->setText(row->isLabel() ? tr("Anchor") :
                         row->kind == "segment" || row->kind == "arrow" || row->kind == "axis"
                             ? tr("Endpoints") : tr("Inputs"));
    const auto count = multi ? 0 : legend ? 1 : row->inputs.size();
    for (int i = 0; i < inputs.size(); ++i) {
        auto *link = inputs[i];
        link->setVisible(i < count);
        if (i >= count)
            continue;
        auto ref = nameOf(row->inputs[i]);
        const bool circle = row->kind == "circle";
        if (circle)
            ref = (i == 0 ? tr("Center %1") : tr("Through %1")).arg(ref);
        link->setFixedWidth(legend ? 58 : circle || count == 1 ? 92 : count == 2 ? 82 : 48);
        link->setText(link->fontMetrics().elidedText(ref, Qt::ElideRight, link->width() - 10));
        link->setAccessibleName(tr("Select %1").arg(ref));
    }
    measureLabel->setVisible(!multi);
    measure->setVisible(!multi);
    if (!multi)
        showMeasure(*row);
    locate->setText(tr("Locate source  ·  Line %1").arg(row->line));
    source->setDeclarationLine(draft ? 0 : row->line);
    // In a multi-selection, dependency handles would be ambiguous drag
    // targets. A single visible construction still exposes hidden inputs.
    const auto refs = multi || row->hidden ? QList<qint64>{} : row->inputs;
    emit selectionChanged(id, refs);
    emit selectionSetChanged(ids, id, refs);
}

std::pair<QString, QString> Inspector::formattedMeasure(const Object &object) {
    auto number = [](const QJsonValue &value) { return QString::number(value.toDouble(), 'g', 9); };
    auto pair = [&](const QJsonValue &value, const QString &pattern) {
        const auto list = value.toArray();
        return list.size() == 2 && list[0].isDouble() && list[1].isDouble()
            ? pattern.arg(number(list[0]), number(list[1])) : tr("Undefined");
    };
    if (object.kind == "scalar") {
        const auto value = object.numerical["value"];
        return {tr("Value"), value.isDouble() ? number(value) : tr("Undefined")};
    }
    if (object.kind == "coords") {
        const auto coord = object.numerical["coord"].toObject();
        auto detail = tr("Origin: %1").arg(pair(coord["origin"], "(%1, %2)")) + "\n" +
                      tr("x: %1, y: %2").arg(pair(coord["xRange"], "[%1, %2]"),
                                             pair(coord["yRange"], "[%1, %2]")) + "\n" +
                      tr("World units: %1").arg(pair(coord["scale"], "(%1, %2)"));
        if (!coord["defined"].toBool(true))
            detail += "\n" + tr("Undefined inputs");
        return {tr("Coordinate bounds"), detail};
    }
    if (object.kind == "plot") {
        const auto plot = object.numerical["plot"].toObject();
        auto detail = pair(plot["domain"], "[%1, %2]");
        if (!plot["defined"].toBool(true))
            detail += "\n" + tr("Undefined inputs");
        return {tr("Domain"), detail};
    }

    if (object.kind == "measure") {
        const QHash<QString, QString> titles{
            {"length", tr("Length")}, {"radius", tr("Radius")}, {"angle", tr("Angle")},
            {"area", tr("Area")}, {"coordinates", tr("Position")}
        };
        return {titles.value(object.appearance["quantity"].toString()),
                object.display.isEmpty() ? tr("Undefined") : object.display};
    }
    const auto value = object.measure;
    auto measureNumber = [](QJsonValue v) { return QString::number(v.toDouble(), 'g', 6); };
    if (value.isArray()) {
        const auto point = value.toArray();
        return {object.isLabel() ? tr("Anchor position") : tr("Position"),
                QString("(%1, %2)").arg(measureNumber(point.at(0)), measureNumber(point.at(1)))};
    }
    const auto &kind = object.kind;
    const auto result = value.isDouble() ? measureNumber(value) : tr("Undefined");
    const bool angle = kind == "angle" || kind == "rightangle";
    if (angle || kind == "line" || kind == "parallel" || kind == "perpendicular"
              || kind == "bisector" || kind == "linebisector" || kind == "tangent")
        return {angle ? tr("Angle") : tr("Direction"), value.isDouble() ? result + "°" : result};
    if (kind == "segment" || kind == "arrow" || kind == "ticks" || kind == "parallelmark" || kind == "axis")
        return {tr("Length"), result};
    if (object.isPoint() || object.isLabel())
        return {object.isLabel() ? tr("Anchor position") : tr("Position"), result};
    return {kind == "triangle" ? tr("Area") : tr("Radius"), result};
}

void Inspector::showMeasure(const Object &object) {
    const auto [key, value] = formattedMeasure(object);
    measureLabel->setText(key);
    measure->setText(value);
    for (int i = 0; i < inputs.size() && i < object.inputs.size(); ++i)
        inputs[i]->setToolTip(objectTip(object.inputs[i]));
    measure->setToolTip(object.kind != "point" ? tr("Calculated from the construction.")
                       : object.locked ? tr("Locked") : tr("Drag the point to move it."));
}

void Inspector::setDraft(bool pending) {
    if (draft == pending)
        return;
    draft = pending;
    setBusy(source->isReadOnly());
    tabs->setTabEnabled(0, !draft);
    if (draft)
        tabs->setCurrentIndex(1);
    source->setDeclarationLine(draft ? 0 : byId.value(selectedId()).line);
}

void Inspector::setBusy(bool busy) {
    if (busy || draft) {
        hover(0);
        pressedEye = 0;
        pressedGroup.clear();
        objects->viewport()->unsetCursor();
    }
    source->setReadOnly(busy);
    properties->setEnabled(!draft && !busy);
}

void Inspector::openInput(QDialog *dialog) {
    inputDialog = dialog;
    dialog->setAttribute(Qt::WA_DeleteOnClose);
    connect(dialog, &QDialog::finished, this, [this] { inputDialog.clear(); });
    dialog->open();
}

// Free the window for recovery controls without discarding unfinished fields.
void Inspector::pauseInput(bool paused) {
    if (!inputDialog)
        return;
    if (paused)
        inputDialog->hide();
    else
        inputDialog->open();
}

void Inspector::rename() {
    if (selectedIds().size() != 1 || draft || source->isReadOnly() || byId.value(selectedId()).locked)
        return;
    const auto original = nameOf(selectedId());
    auto *dialog = new QInputDialog(this);
    dialog->setWindowTitle(tr("Rename object"));
    dialog->setLabelText(tr("New name for this object and all references"));
    dialog->setTextValue(original);
    connect(dialog, &QInputDialog::textValueSelected, this, [this, original](const QString &replacement) {
        if (replacement != original)
            emit editRequested({{"op", "rename"}, {"name", original}, {"to", replacement}});
    });
    openInput(dialog);
}

void Inspector::changeColor(QColor color) {
    const auto ids = selectedIds();
    const auto primary = byId.constFind(selectedId());
    if (ids.isEmpty() || primary == byId.cend() || draft || source->isReadOnly() ||
        std::ranges::any_of(ids, [this](qint64 id) { return byId.constFind(id)->locked; }))
        return;
    QHash<QString, QColor> originals;
    const auto names = selectedNames();
    for (auto id : ids)
        originals.insert(nameOf(id), byId.constFind(id)->color());
    auto change = [this, names, originals](const QColor &selected) {
        if (!selected.isValid())
            return;
        QJsonArray edits;
        for (const auto &target : names) {
            if (originals.value(target) != selected)
                edits.append(QJsonObject{{"op", "style"}, {"name", target}, {"color", selected.name()}});
        }
        emitEdits(edits, names.size() > 1);
    };
    if (color.isValid())
        return change(color);
    auto *dialog = new QColorDialog(primary->color(), this);
    dialog->setOption(QColorDialog::DontUseNativeDialog);
    dialog->setWindowTitle(tr("Object color"));
    connect(dialog, &QColorDialog::colorSelected, this, change);
    openInput(dialog);
}

void Inspector::editStyle() {
    const auto ids = selectedIds();
    const auto row = byId.constFind(selectedId());
    if (ids.isEmpty() || row == byId.cend() || draft || source->isReadOnly() ||
        std::ranges::any_of(ids, [this](qint64 id) { return byId.constFind(id)->locked; }))
        return;
    const bool batch = ids.size() > 1;
    QSet<QString> allowed, mixed;
    if (batch) {
        auto fields = [](const Object &object) {
            QSet<QString> result{"color", "opacity"};
            const auto &style = object.appearance;
            if (style["defaultFontSize"].isDouble()) {
                result.insert("fontSize");
                if (style["defaultPointRadius"].isDouble())
                    result.insert("pointRadius");
            } else {
                result.unite({"width", "dash", "strokeOpacity"});
                if (object.kind == "arrow")
                    result.insert("arrow");
                if (object.kind == "circle" || object.kind == "incircle" ||
                    object.kind == "circumcircle" || object.kind == "triangle")
                    result.unite({"fill", "fillOpacity"});
            }
            if (object.kind == "measure")
                result.unite({"unit", "precision"});
            return result;
        };
        auto effective = [](const Object &object, const QString &key) -> QJsonValue {
            const auto &style = object.appearance;
            if (!style[key].isNull() && !style[key].isUndefined())
                return style[key];
            if (key == "width") return style["defaultWidth"];
            if (key == "fontSize") return style["defaultFontSize"];
            if (key == "pointRadius") return style["defaultPointRadius"];
            if (key == "opacity" || key == "fillOpacity" || key == "strokeOpacity") return 1.;
            if (key == "dash") return "solid";
            if (key == "arrow") return "end";
            if (key == "fill") return "none";
            if (key == "precision") return 2;
            if (key == "unit") return style["quantity"].toString() == "angle" ? "deg" : "none";
            return QJsonValue();
        };
        allowed = fields(*row);
        for (auto id : ids) {
            const auto &object = *byId.constFind(id);
            allowed.intersect(fields(object));
            if (object.appearance["quantity"] != row->appearance["quantity"])
                allowed.remove("unit");
        }
        for (const auto &key : allowed) {
            const auto initial = effective(*row, key);
            if (std::ranges::any_of(ids, [&](qint64 id) {
                    return effective(*byId.constFind(id), key) != initial;
                }))
                mixed.insert(key);
        }
    }
    const auto title = batch ? tr("%1 objects selected").arg(ids.size()) : row->item->text(0);
    auto *dialog = new StyleEditor(title, row->kind, row->appearance, this, allowed, mixed, batch);
    const auto names = selectedNames();
    connect(dialog, &StyleEditor::editRequested, this, [this, names, batch](const QJsonObject &command) {
        QJsonArray edits;
        for (const auto &target : names) {
            auto edit = command;
            edit["name"] = target;
            edits.append(edit);
        }
        emitEdits(edits, batch);
    });
    openInput(dialog);
}
