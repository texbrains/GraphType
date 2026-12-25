#include "studio.h"
#include "canvas.h"

#include <QButtonGroup>
#include <QFontDatabase>
#include <QShortcut>
#include <QHeaderView>
#include <QLabel>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSplitter>
#include <QTreeWidget>
#include <QVBoxLayout>

namespace {
QPushButton *button(QHBoxLayout *row, QString text, QKeySequence key = {}) {
    auto *b = new QPushButton(text);
    if (!key.isEmpty()) {
        b->setShortcut(key);
        b->setToolTip(key.toString(QKeySequence::NativeText));
    }
    row->addWidget(b);
    return b;
}

QLabel *label(QHBoxLayout *row, QString text, QString role) {
    auto *value = new QLabel(text);
    value->setObjectName(role);
    row->addWidget(value);
    return value;
}
}

Studio::Studio() {
    setObjectName("studio");
    resize(1200, 800);
    auto *layout = new QVBoxLayout(this);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(0);

    auto *bar = new QHBoxLayout;
    bar->setContentsMargins(20, 13, 20, 13);
    bar->setSpacing(8);
    layout->addLayout(bar);
    label(bar, "GraphType", "brand");
    auto *blank = button(bar, "新建", QKeySequence::New);
    auto *load = button(bar, "打开", QKeySequence::Open);
    auto *store = button(bar, "保存", QKeySequence::Save);
    auto *copy = button(bar, "另存为", QKeySequence("Ctrl+Shift+S"));
    bar->addSpacing(12);
    undo = button(bar, "撤销", QKeySequence::Undo);
    redo = button(bar, "重做", QKeySequence::Redo);
    bar->addStretch();
    exportButton = button(bar, "导出 SVG", QKeySequence("Ctrl+E"));
    exportButton->setObjectName("primary");
    auto *line = new QFrame;
    line->setObjectName("rule");
    line->setFixedHeight(1);
    layout->addWidget(line);

    auto *split = new QSplitter;
    layout->addWidget(split, 1);
    auto *sidebar = new QWidget;
    sidebar->setMinimumWidth(330);
    auto *side = new QVBoxLayout(sidebar);
    side->setContentsMargins(18, 16, 18, 14);
    side->setSpacing(10);
    auto *title = new QHBoxLayout;
    label(title, "绘图源码", "heading");
    title->addStretch();
    label(title, QKeySequence("Ctrl+Return").toString(QKeySequence::NativeText) + " 应用", "summary");
    side->addLayout(title);
    source = new QPlainTextEdit;
    auto mono = QFontDatabase::systemFont(QFontDatabase::FixedFont);
    mono.setFamilies({"Cascadia Mono", "Menlo", "DejaVu Sans Mono", "Consolas", mono.family()});
    source->setFont(mono);
    source->setPlaceholderText("A = (0, 0)\nB = (4, 0)\nM = midpoint(A, B)\ns = segment(A, B)\nc = circle(M, A)");
    source->setLineWrapMode(QPlainTextEdit::NoWrap);
    source->installEventFilter(this);
    side->addWidget(source, 5);
    auto *edit = new QHBoxLayout;
    restore = button(edit, "还原源码");
    edit->addStretch();
    applyButton = button(edit, "应用修改");
    applyButton->setObjectName("primary");
    side->addLayout(edit);
    side->addSpacing(8);

    auto *objectTitle = new QHBoxLayout;
    label(objectTitle, "几何对象", "heading");
    objectTitle->addStretch();
    color = button(objectTitle, "颜色");
    rename = button(objectTitle, "重命名");
    rename->setToolTip("同步更新引用，并保留对象样式");
    side->addLayout(objectTitle);
    objects = new QTreeWidget;
    objects->setColumnCount(2);
    objects->setHeaderHidden(true);
    objects->setRootIsDecorated(false);
    objects->header()->setStretchLastSection(false);
    objects->header()->setSectionResizeMode(0, QHeaderView::Stretch);
    objects->header()->setSectionResizeMode(1, QHeaderView::ResizeToContents);
    side->addWidget(objects, 4);
    split->addWidget(sidebar);
    auto *workspace = new QWidget;
    auto *drawing = new QVBoxLayout(workspace);
    drawing->setContentsMargins(0, 0, 0, 0);
    drawing->setSpacing(0);
    auto *tools = new QHBoxLayout;
    tools->setContentsMargins(16, 10, 16, 10);
    tools->setSpacing(6);
    auto *group = new QButtonGroup(this);
    canvas = new Canvas(workspace);
    auto tool = [&](const QString &name, Canvas::Tool mode) {
        auto *action = button(tools, name);
        group->addButton(action);
        action->setCheckable(true);
        connect(action, &QPushButton::clicked, this, [this, mode] { canvas->setTool(mode); });
        return action;
    };
    auto *select = tool("选择", Canvas::Tool::Select);
    select->setChecked(true);
    auto *escape = new QShortcut(QKeySequence(Qt::Key_Escape), this);
    connect(escape, &QShortcut::activated, select, &QPushButton::click);
    tool("点", Canvas::Tool::Point);
    tool("线段", Canvas::Tool::Segment);
    tool("中点", Canvas::Tool::Midpoint);
    tool("圆", Canvas::Tool::Circle);
    tools->addStretch();
    fit = button(tools, "适配画布");
    drawing->addLayout(tools);
    drawing->addWidget(canvas, 1);
    split->addWidget(workspace);
    split->setChildrenCollapsible(false);
    split->setStretchFactor(1, 1);
    split->setSizes({380, 820});

    auto *status = new QHBoxLayout;
    status->setContentsMargins(18, 9, 18, 9);
    notice = label(status, {}, "summary");
    notice->setTextFormat(Qt::PlainText);
    notice->setWordWrap(true);
    status->setStretch(0, 1);
    summary = label(status, {}, "summary");
    layout->addLayout(status);

    connect(blank, &QPushButton::clicked, this, [this, select] {
        if (confirmClose() && submit({{"op", "new"}})) {
            path.clear();
            saved = state["document"].toObject();
            select->click();
        }
    });
    connect(fit, &QPushButton::clicked, this, [this] { submit({{"op", "fit"}}); });
    connect(canvas, &Canvas::toolChanged, this, &Studio::updateControls);
    connect(canvas, &Canvas::add, this, &Studio::addObject);
    connect(load, &QPushButton::clicked, this, &Studio::open);
    connect(store, &QPushButton::clicked, this, [this] { save(false); });
    connect(copy, &QPushButton::clicked, this, [this] { save(true); });
    connect(exportButton, &QPushButton::clicked, this, &Studio::exportSvg);
    connect(undo, &QPushButton::clicked, this, [this] { submit({{"op", "undo"}}); });
    connect(redo, &QPushButton::clicked, this, [this] { submit({{"op", "redo"}}); });
    connect(applyButton, &QPushButton::clicked, this, &Studio::apply);
    connect(restore, &QPushButton::clicked, this, [this] {
        source->setPlainText(state["source"].toString());
    });
    connect(source, &QPlainTextEdit::textChanged, this, &Studio::updateControls);
    connect(color, &QPushButton::clicked, this, &Studio::chooseColor);
    connect(rename, &QPushButton::clicked, this, &Studio::renameObject);
    connect(objects, &QTreeWidget::itemSelectionChanged, this, &Studio::updateControls);
    connect(canvas, &Canvas::selected, this, [this](const QString &name) {
        const auto rows = objects->findItems(name, Qt::MatchExactly);
        if (!rows.isEmpty())
            objects->setCurrentItem(rows.first());
    });
    connect(canvas, &Canvas::moved, this, [this](const QString &name, double x, double y, bool preview) {
        submit({{"op", "move"}, {"name", name}, {"x", x}, {"y", y}, {"preview", preview}}, preview);
    });

    setWindowTitle("GraphType");
    if (submit({{"op", "inspect"}})) {
        saved = state["document"].toObject();
        updateControls();
    } else {
        split->setEnabled(false);
        for (auto *command : findChildren<QPushButton *>())
            command->setEnabled(false);
    }
}
