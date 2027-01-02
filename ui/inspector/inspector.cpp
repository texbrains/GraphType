#include "inspector.h"
#include "theme.h"
#include "tree_roles.h"
#include "icons/icons.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QGridLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QPushButton>
#include <QScrollBar>
#include <QScrollArea>
#include <QResizeEvent>
#include <QShortcut>
#include <QSignalBlocker>
#include <QTabWidget>
#include <QToolButton>
#include <QTreeWidget>
#include <QVBoxLayout>

using namespace InspectorDetail;

namespace {
// Scroll only the property region; the tabs and their editing controls keep
// their own space. Content changes never force the editor below its budget.
class PropertyScroll final : public QScrollArea {
public:
    using QScrollArea::QScrollArea;
    QSize sizeHint() const override {
        if (!widget()) return {0, 0};
        auto size = widget()->sizeHint();
        size.setHeight(qMin(maximumHeight(), size.height()));
        return size;
    }
    QSize minimumSizeHint() const override { return {0, 44}; }
protected:
    bool event(QEvent *event) override {
        const auto result = QScrollArea::event(event);
        if (event->type() == QEvent::LayoutRequest) updateGeometry();
        return result;
    }
};

// Only the session reply commits a new check state. Clicking dispatches the command.
class ObjectCheckBox final : public QCheckBox {
public:
    using QCheckBox::QCheckBox;
private:
    void nextCheckState() override {}
};

QLabel *label(const QString &text, const QString &role = {}) {
    auto *value = new QLabel(text);
    value->setObjectName(role);
    value->setTextFormat(Qt::PlainText);
    return value;
}

QPushButton *iconButton(Icons::Shape shape, const QString &id, const QString &title) {
    auto *button = new QPushButton;
    button->setObjectName(id);
    button->setProperty("iconOnly", true);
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
    propertyScroll = new PropertyScroll(this);
    propertyScroll->setObjectName("propertyScroll");
    propertyScroll->setWidgetResizable(true);
    propertyScroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    propertyScroll->setFrameShape(QFrame::NoFrame);
    propertyScroll->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Maximum);
    auto *propertyContent = new QWidget;
    auto *propertyLayout = new QVBoxLayout(propertyContent);
    propertyLayout->setContentsMargins(0, 0, 0, 0);
    propertyLayout->setSpacing(0);
    propertyScroll->setWidget(propertyContent);
    side->addWidget(propertyScroll);
    properties = new QWidget;
    properties->setObjectName("properties");
    buildProperties();
    propertyLayout->addWidget(properties);
    buildNumericalControls(propertyLayout);
    objectDiagnostic = label({}, "objectDiagnostic");
    objectDiagnostic->setTextFormat(Qt::PlainText);
    objectDiagnostic->setWordWrap(true);
    objectDiagnostic->setMaximumHeight(52);
    objectDiagnostic->hide();
    propertyLayout->addWidget(objectDiagnostic);
    propertyScroll->hide();
    tabs = new QTabWidget;
    tabs->setDocumentMode(true);
    tabs->setIconSize({17, 17});
    side->addWidget(tabs, 1);
    connect(tabs,&QTabWidget::currentChanged,this,[this]{updatePropertyBudget();});

    auto *list = new QWidget;
    auto *body = new QVBoxLayout(list);
    body->setContentsMargins(10, 10, 10, 10);
    body->setSpacing(4);
    objectSearch = new QLineEdit;
    objectSearch->setObjectName("objectSearch");
    objectSearch->setClearButtonEnabled(true);
    objectSearch->setPlaceholderText(tr("Search objects"));
    objectSearch->setAccessibleName(tr("Search objects"));
    auto *searchRow=new QHBoxLayout;
    searchRow->setContentsMargins(0,0,0,0);
    searchRow->setSpacing(4);
    searchRow->addWidget(objectSearch,1);
    objectFilter = new QComboBox;
    objectFilter->setObjectName("objectRoleFilter");
    objectFilter->addItems({tr("All objects"),tr("Automatic helpers"),tr("Regular objects")});
    objectFilter->setAccessibleName(tr("Filter by object role"));
    objectFilter->setMaximumWidth(122);
    searchRow->addWidget(objectFilter);
    body->addLayout(searchRow);
    connect(objectFilter,&QComboBox::currentIndexChanged,this,[this]{filterObjects();});
    auto *groupActions = new QHBoxLayout;
    groupActions->setContentsMargins(0, 0, 0, 0);
    auto *expand = new QPushButton(tr("Expand all"));
    expand->setObjectName("expandObjectGroups");
    expand->setProperty("uiRole", "ghost");
    auto *collapse = new QPushButton(tr("Collapse all"));
    collapse->setObjectName("collapseObjectGroups");
    collapse->setProperty("uiRole", "ghost");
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
    objects->setColumnCount(4);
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
    objects->header()->setSectionResizeMode(diagnosticColumn, QHeaderView::Fixed);
    objects->setColumnWidth(diagnosticColumn, 30);
    objects->setColumnHidden(diagnosticColumn, true);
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
    fold->setProperty("uiRole", "ghost");
    auto *unfold = new QPushButton(tr("Unfold all"));
    unfold->setObjectName("unfoldSource");
    unfold->setProperty("uiRole", "ghost");
    foldActions->addWidget(fold);
    foldActions->addWidget(unfold);
    auto *wrap = new QCheckBox(tr("Wrap"));
    wrap->setObjectName("wrapSource");
    wrap->setAccessibleName(tr("Wrap lines"));
    wrap->setToolTip(tr("Wrap long source lines visually without changing the source."));
    wrap->setChecked(source->visualWrap());
    foldActions->addWidget(wrap);
    foldActions->addStretch();
    connect(wrap, &QCheckBox::toggled, source, &SourceEditor::setVisualWrap);
    editor->addLayout(foldActions);
    connect(fold, &QPushButton::clicked, source, &SourceEditor::foldAll);
    connect(unfold, &QPushButton::clicked, source, &SourceEditor::unfoldAll);
    sliderExact->installEventFilter(this);
    source->setObjectName("source");
    source->setAccessibleName(tr("Drawing source"));
    source->setPlaceholderText("A = (0, 0)\nB = (4, 0)\nM = midpoint(A, B)\ns = segment(A, B)\nc = circle(M, A)");
    auto *sourceFeedback = new QHBoxLayout;
    sourceFeedback->setContentsMargins(12, 0, 12, 0);
    sourceError = label({}, "sourceError");
    sourceError->setTextFormat(Qt::PlainText);
    sourceError->setWordWrap(true);
    sourceError->setMaximumHeight(55);
    sourceError->hide();
    sourceErrorLocate = new QPushButton(tr("Locate error"));
    sourceErrorLocate->setObjectName("locateSourceError");
    sourceErrorLocate->setProperty("uiRole", "ghost");
    sourceErrorLocate->hide();
    sourceFeedback->addWidget(sourceError, 1);
    sourceFeedback->addWidget(sourceErrorLocate);
    editor->addLayout(sourceFeedback);
    connect(sourceErrorLocate, &QPushButton::clicked, this, [this] { locateDiagnosticLine(sourceErrorLine); });
    editor->addWidget(source, 1);
    auto *actions = new QHBoxLayout;
    actions->setContentsMargins(12, 0, 12, 0);
    restore->setObjectName("restore");
    apply->setObjectName("apply");
    apply->setProperty("uiRole", "primary");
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
    connect(&Theme::controller(), &Theme::Controller::changed, this, [this] {
        const auto &c = Theme::colors();
        const QSignalBlocker block(objects);
        const auto selected = selectedIds();
        for (int i = 0; i < objects->topLevelItemCount(); ++i) {
            auto *group = objects->topLevelItem(i);
            group->setForeground(0, c.groupText);
            group->setBackground(0, c.groupBackground);
        }
        for (auto &row : byId) {
            row.item->setIcon(0, Icons::object(row.kind, row.color()));
            row.item->setForeground(0, row.hidden ? QBrush(c.subtle) : QBrush());
            row.item->setForeground(1, row.hidden ? c.subtle : c.muted);
        }
        const auto row = byId.constFind(selectedId());
        if (row != byId.cend()) {
            symbol->setPixmap((selected.size() > 1 ? Icons::get(Icons::Objects) : row->item->icon(0))
                                  .pixmap({24, 24}, devicePixelRatioF()));
            const auto current = row->color();
            const bool common = std::ranges::all_of(selected, [this, current](qint64 id) {
                return byId.constFind(id)->color() == current;
            });
            for (auto *button : colors) {
                const auto color = button->property("shade").value<QColor>();
                button->setIcon(Icons::swatch(color, common && color == current));
            }
        }
        objects->viewport()->update();
    });
}

void Inspector::resizeEvent(QResizeEvent *event) {
    QWidget::resizeEvent(event);
    updatePropertyBudget();
}

void Inspector::updatePropertyBudget() {
    if (!propertyScroll || !propertyScroll->widget()) return;
    // At a 600px window, the sidebar receives roughly 500 px. Reserve about
    // 345 px for the active tab, including its controls. At large sizes the
    // properties may use up to 45% of the available sidebar height.
    const bool sourceTab = tabs && tabs->currentIndex()==1;
    const int limit = qMax(56, qMin(height() * (sourceTab ? 33 : 45) / 100, height() - (sourceTab ? 365 : 345)));
    propertyScroll->setMaximumHeight(limit);
    propertyScroll->updateGeometry();
}

void Inspector::buildProperties() {
    auto *group = new QVBoxLayout(properties);
    group->setContentsMargins(12, 12, 12, 12);
    group->setSpacing(8);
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
    selectionActions = new QWidget;
    selectionActions->setObjectName("selectionActions");
    auto *quickLayout = new QGridLayout(selectionActions);
    quickLayout->setContentsMargins(0,0,0,0);
    quickLayout->setSpacing(4);
    for(int i=0;i<3;++i){
        auto *button=new QToolButton(selectionActions);
        button->setObjectName(QString("selectionQuick%1").arg(i));
        button->setToolButtonStyle(Qt::ToolButtonTextOnly);
        button->setSizePolicy(QSizePolicy::Ignored,QSizePolicy::Preferred);
        quickLayout->addWidget(button,i/2,i%2);
        quickActions.append(button);
    }
    selectionActions->hide();
    group->addWidget(selectionActions);
    propertyDetails = new QWidget;
    propertyDetails->setObjectName("propertyDetails");
    auto *details = new QVBoxLayout(propertyDetails);
    details->setContentsMargins(0, 0, 0, 0);
    details->setSpacing(8);
    group->addWidget(propertyDetails);
    connect(toggle, &QToolButton::clicked, this, [this, toggle] {
        const bool expand = propertyDetails->isHidden();
        propertyDetails->setVisible(expand);
        updateNumericalControls();
        updatePropertyBudget();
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
        button->setProperty("iconOnly", true);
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
    addMeasurement->setObjectName("addMeasurement");
    addMeasurement->setAccessibleName(tr("Add measurement label"));
    reading->addWidget(addMeasurement);
    grid->addLayout(reading, 2, 1);
    auto *actions = new QHBoxLayout;
    editStyleButton = new QPushButton(tr("Style…"));
    editStyleButton->setAccessibleName(tr("Edit object style"));
    editStyleButton->setObjectName("editStyle");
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

    arrangeButton->hide();
    details->addWidget(arrangeButton);
}

void Inspector::retranslate() {
    if (sourceErrorLocate)
        sourceErrorLocate->setText(tr("Locate error"));
    apply->setText(tr("Apply changes"));
    restore->setText(tr("Revert source"));
    objectSearch->setPlaceholderText(tr("Search objects"));
    objectSearch->setAccessibleName(tr("Search objects"));
    objectFilter->setItemText(0,tr("All objects"));
    objectFilter->setItemText(1,tr("Automatic helpers"));
    objectFilter->setItemText(2,tr("Regular objects"));
    objectFilter->setAccessibleName(tr("Filter by object role"));
    objects->setAccessibleName(tr("Objects"));
    source->setAccessibleName(tr("Drawing source"));
    tabs->setTabText(0, tr("Objects"));
    tabs->setTabText(1, tr("Source"));
    findChild<QPushButton *>("expandObjectGroups")->setText(tr("Expand all"));
    findChild<QPushButton *>("collapseObjectGroups")->setText(tr("Collapse all"));
    findChild<QPushButton *>("foldSource")->setText(tr("Fold all"));
    findChild<QPushButton *>("unfoldSource")->setText(tr("Unfold all"));
    auto *wrap = findChild<QCheckBox *>("wrapSource");
    wrap->setText(tr("Wrap"));
    wrap->setAccessibleName(tr("Wrap lines"));
    wrap->setToolTip(tr("Wrap long source lines visually without changing the source."));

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
                                 object.renderable() ? (object.hidden ? tr("Show object") : tr("Hide object")) : QString());
        }
        filterObjects();
        objects->doItemsLayout();
        objects->verticalScrollBar()->setValue(scroll);
    }
    retranslateNumerical();
    showSelection();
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

void Inspector::setBusy(bool running) {
    busy = running;
    if (busy || draft) {
        hover(0);
        pressedEye = 0;
        pressedGroup.clear();
        objects->viewport()->unsetCursor();
    }
    source->setReadOnly(busy);
    properties->setEnabled(!draft && !busy);
    updateNumericalEnabled();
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
