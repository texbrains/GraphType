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
#include <QMenu>
#include <QMouseEvent>
#include <QPushButton>
#include <QScrollBar>
#include <QTabWidget>
#include <QToolTip>
#include <QTreeWidget>
#include <QVBoxLayout>

namespace {
constexpr int eyeColumn = 2;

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
    empty = label(tr("Place a point on the canvas or enter a construction in Source."), "empty");
    empty->setWordWrap(true);
    empty->setAlignment(Qt::AlignCenter);
    body->addWidget(empty, 1);
    objects = new QTreeWidget;
    objects->setColumnCount(3);
    objects->setHeaderHidden(true);
    objects->setRootIsDecorated(false);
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
    body->addWidget(objects, 1);
    tabs->addTab(list, Icons::get(Icons::Objects), tr("Objects"));

    auto *code = new QWidget;
    auto *editor = new QVBoxLayout(code);
    editor->setContentsMargins(0, 10, 0, 12);
    editor->setSpacing(8);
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
    connect(source, &SourceEditor::lineActivated, this, [this](int line) {
        const auto id = byLine.value(line);
        if (!draft && !source->isReadOnly() && id && id != selectedId())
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
    group->addLayout(heading);

    auto *states = new QHBoxLayout;
    visibleCheck = new ObjectCheckBox(tr("Visible"));
    pointLabelCheck = new ObjectCheckBox(tr("Point name"));
    lockedCheck = new ObjectCheckBox(tr("Locked"));
    states->addWidget(visibleCheck);
    states->addStretch();
    states->addWidget(pointLabelCheck);
    states->addStretch();
    states->addWidget(lockedCheck);
    group->addLayout(states);

    auto *grid = new QGridLayout;
    grid->setHorizontalSpacing(14);
    grid->setVerticalSpacing(10);
    grid->setColumnStretch(1, 1);
    group->addLayout(grid);
    auto *palette = new QHBoxLayout;
    palette->setSpacing(1);
    grid->addWidget(label(tr("Color"), "key"), 0, 0);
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
    grid->addWidget(measure, 2, 1);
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
    group->addLayout(actions);
}

qint64 Inspector::selectedId() const {
    return itemId(objects->currentItem());
}

bool Inspector::selectedIsPoint() const {
    const auto row = byId.constFind(selectedId());
    return row != byId.cend() && row->isPoint();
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
            emit contextRequested(itemId(item), view->mapToGlobal(pos));
            return true;
        }
        if (watched != view)
            return false;
        // Selection can resize the properties above the list. Defer it until release.
        if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonRelease) {
            const auto *mouse = static_cast<QMouseEvent *>(event);
            const auto pos = mouse->position().toPoint();
            if (event->type() == QEvent::MouseButtonPress && mouse->button() == Qt::RightButton)
                return true;
            if (mouse->button() == Qt::LeftButton) {
                const auto eye = objects->columnAt(pos.x()) == eyeColumn ? itemId(objects->itemAt(pos)) : 0;
                if (event->type() == QEvent::MouseButtonPress && eye) {
                    pressedEye = eye;
                    return true;
                }
                if (event->type() == QEvent::MouseButtonRelease && pressedEye) {
                    if (std::exchange(pressedEye, 0) == eye) {
                        select(eye);
                        visibleCheck->click();
                    }
                    return true;
                }
            }
        }
        if (event->type() == QEvent::Enter || event->type() == QEvent::MouseMove) {
            const auto pos = event->type() == QEvent::Enter ? view->mapFromGlobal(QCursor::pos())
                : static_cast<QMouseEvent *>(event)->position().toPoint();
            const auto id = itemId(objects->itemAt(pos));
            if (id && objects->columnAt(pos.x()) == eyeColumn)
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
    auto *item = byId.value(id).item;
    objects->setCurrentItem(item, 0, QItemSelectionModel::ClearAndSelect | QItemSelectionModel::Rows);
    if (item)
        objects->scrollToItem(item);
}

void Inspector::updateScene(const QJsonObject &reply, bool newDocument) {
    if (reply.contains("objects")) {
        rebuild(reply["objects"].toArray(), newDocument ? 0 : selectedId());
        showSelection();
        return;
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
    if (reply.contains("measurements")) {
        const auto delta = reply["measurements"].toObject();
        for (auto it = delta.begin(); it != delta.end(); ++it) {
            auto row = byId.find(it.key().toLongLong());
            if (row != byId.end())
                row->measure = it.value();
        }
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
    }
    for (auto key : {"color", "width", "dash", "fill", "opacity", "arrow", "fontSize"})
        row.appearance.insert(key, item[key]);
    row.item->setForeground(0, row.hidden ? QBrush(QColor("#858b98")) : QBrush());
    row.item->setForeground(1, QColor(row.hidden ? "#858b98" : "#656c79"));
    row.item->setIcon(1, row.locked ? lockIcon : QIcon());
    row.item->setIcon(eyeColumn, row.hidden ? hiddenIcon : visibleIcon);
    row.item->setData(eyeColumn, Qt::AccessibleTextRole, row.hidden ? tr("Show object") : tr("Hide object"));
}

void Inspector::rebuild(const QJsonArray &rows, qint64 selection) {
    hover(0);
    pressedEye = 0;
    objects->viewport()->unsetCursor();
    const QSignalBlocker block(objects);
    objects->clear();
    byId.clear();
    byLine.clear();
    const QHash<QString, QString> labels{
        {"point", tr("Free point")}, {"triangle", tr("Triangle")}, {"midpoint", tr("Midpoint")},
        {"circle", tr("Circle")}, {"segment", tr("Segment")}, {"incircle", tr("Incircle")},
        {"circumcircle", tr("Circumcircle")}, {"arrow", tr("Arrow")}, {"formula", tr("Formula")},
        {"text", tr("Text")}, {"line", tr("Line")}, {"intersect", tr("Intersection")},
        {"axis", tr("Axis")}, {"legend", tr("Legend")},
        {"foot", tr("Foot of perpendicular")}, {"parallel", tr("Parallel line")},
        {"perpendicular", tr("Perpendicular line")}, {"bisector", tr("Angle bisector")},
        {"tangent", tr("Tangent")}, {"angle", tr("Angle")}, {"rightangle", tr("Right angle")},
        {"ticks", tr("Tick marks")}, {"parallelmark", tr("Parallel marks")}
    };
    for (const auto &entry : rows) {
        const auto row = entry.toObject();
        const auto id = row["id"].toInteger();
        const auto kind = row["kind"].toString();
        const auto line = row["line"].toInt();
        auto *item = new QTreeWidgetItem(objects, {row["name"].toString(), labels.value(kind)});
        item->setData(0, Qt::UserRole, id);
        QList<qint64> refs;
        for (const auto &input : row["inputs"].toArray())
            refs.append(input.toInteger());
        auto object = byId.insert(id, Object{item, kind, refs, row["measure"], line, {}});
        updateAppearance(*object, row);
        byLine.insert(line, id);
    }
    objects->setVisible(!rows.isEmpty());
    empty->setVisible(rows.isEmpty());
    select(selection);
}

void Inspector::showSelection() {
    hover(0);
    const auto id = selectedId();
    const auto row = byId.constFind(id);
    properties->setVisible(row != byId.cend());
    if (row == byId.cend()) {
        source->setDeclarationLine(0);
        emit selectionChanged(0, {});
        return;
    }

    const auto text = row->item->text(0);
    name->setText(name->fontMetrics().elidedText(text, Qt::ElideRight, 115));
    name->setToolTip(text);
    symbol->setPixmap(row->item->icon(0).pixmap({24, 24}, devicePixelRatioF()));
    type->setText(row->item->text(1));
    visibleCheck->setChecked(!row->hidden);
    pointLabelCheck->setVisible(selectedIsPoint());
    pointLabelCheck->setChecked(!row->labelHidden);
    lockedCheck->setChecked(row->locked);
    const auto current = row->color();
    for (auto *button : colors) {
        const auto color = button->property("shade").value<QColor>();
        button->setEnabled(!row->locked);
        button->setIcon(Icons::swatch(color, color == current));
    }
    inputsLabel->setVisible(!row->inputs.isEmpty());
    const bool legend = row->kind == "legend";
    series->setVisible(legend);
    if (legend)
        series->setText(tr("Series (%1)").arg(row->inputs.size() - 1));
    inputsLabel->setText(row->isLabel() ? tr("Anchor") :
                         row->kind == "segment" || row->kind == "arrow" || row->kind == "axis"
                             ? tr("Endpoints") : tr("Inputs"));
    const auto count = legend ? 1 : row->inputs.size();
    for (int i = 0; i < inputs.size(); ++i) {
        auto *link = inputs[i];
        link->setVisible(i < count);
        if (i >= count)
            continue;
        auto ref = byId.value(row->inputs[i]).item->text(0);
        const bool circle = row->kind == "circle";
        if (circle)
            ref = (i == 0 ? tr("Center %1") : tr("Through %1")).arg(ref);
        link->setFixedWidth(legend ? 58 : circle || count == 1 ? 92 : count == 2 ? 82 : 48);
        link->setText(link->fontMetrics().elidedText(ref, Qt::ElideRight, link->width() - 10));
        link->setAccessibleName(tr("Select %1").arg(ref));
    }
    showMeasure(*row);
    locate->setText(tr("Locate source  ·  Line %1").arg(row->line));
    source->setDeclarationLine(draft ? 0 : row->line);
    // A visible construction can be temporarily undefined. Its inputs still
    // need handles so the user can separate coincident endpoints.
    emit selectionChanged(id, row->hidden ? QList<qint64>{} : row->inputs);
}

std::pair<QString, QString> Inspector::formattedMeasure(const Object &object) {
    const auto value = object.measure;
    auto number = [](QJsonValue v) { return QString::number(v.toDouble(), 'g', 6); };
    if (value.isArray()) {
        const auto point = value.toArray();
        return {object.isLabel() ? tr("Anchor position") : tr("Position"),
                QString("(%1, %2)").arg(number(point.at(0)), number(point.at(1)))};
    }
    const auto &kind = object.kind;
    const auto result = value.isDouble() ? number(value) : tr("Undefined");
    const bool angle = kind == "angle" || kind == "rightangle";
    if (angle || kind == "line" || kind == "parallel" || kind == "perpendicular"
              || kind == "bisector" || kind == "tangent")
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
        objects->viewport()->unsetCursor();
    }
    source->setReadOnly(busy);
    properties->setEnabled(!draft && !busy);
}

void Inspector::rename() {
    if (!selectedId() || draft || source->isReadOnly() || byId.value(selectedId()).locked)
        return;
    auto original = objects->currentItem()->text(0);
    bool ok;
    const auto replacement = QInputDialog::getText(this, tr("Rename object"),
        tr("New name for this object and all references"), QLineEdit::Normal, original, &ok);
    if (ok && replacement != original)
        emit editRequested({{"op", "rename"}, {"name", original}, {"to", replacement}});
}

void Inspector::changeColor(QColor color) {
    const auto row = byId.value(selectedId());
    if (!row.item || row.locked || draft || source->isReadOnly())
        return;
    const auto target = row.item->text(0);
    if (!color.isValid())
        color = QColorDialog::getColor(row.color(), this, tr("Object color"));
    if (color.isValid() && color != row.color())
        emit editRequested({{"op", "style"}, {"name", target}, {"color", color.name()}});
}

void Inspector::editStyle() {
    const auto row = byId.constFind(selectedId());
    if (row == byId.cend() || row->locked || draft || source->isReadOnly())
        return;
    auto *dialog = new StyleEditor(row->item->text(0), row->kind, row->appearance, this);
    dialog->setAttribute(Qt::WA_DeleteOnClose);
    connect(dialog, &StyleEditor::editRequested, this, &Inspector::editRequested);
    dialog->open();
}
