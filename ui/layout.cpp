#include "studio.h"
#include "canvas.h"

#include <QButtonGroup>
#include <QComboBox>
#include <QLocale>
#include <QSettings>
#include <QFontDatabase>
#include <QShortcut>
#include <QHeaderView>
#include <QLabel>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSplitter>
#include <QPainter>
#include <QRegularExpression>
#include <QSyntaxHighlighter>
#include <QTreeWidget>
#include <QVBoxLayout>

namespace {
class DrawingHighlighter final : public QSyntaxHighlighter {
public:
    using QSyntaxHighlighter::QSyntaxHighlighter;

private:
    void highlightBlock(const QString &line) override {
        static const QRegularExpression tokens(
            R"(#.*|[a-zA-Z_]\w*(?=\s*\()|(?<!\w)[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)");
        auto matches = tokens.globalMatch(line);
        while (matches.hasNext()) {
            const auto match = matches.next();
            const auto first = match.capturedView().front();
            const auto color = first == '#' ? "#687b8c" : first.isLetter() || first == '_'
                ? "#08786b" : "#95471f";
            setFormat(match.capturedStart(), match.capturedLength(), QColor(color));
        }
    }
};

QPushButton *button(QHBoxLayout *row, const QString &id, const QString &text, QKeySequence key = {}) {
    auto *b = new QPushButton(text);
    b->setObjectName(id);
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
    auto *brand = label(bar, {}, "brand");
    brand->setAccessibleName("GraphType");
    QSvgRenderer logo(QStringLiteral(":/wordmark.svg"));
    const QSize size(138, 28);
    QPixmap mark(size * devicePixelRatioF());
    mark.setDevicePixelRatio(devicePixelRatioF());
    mark.fill(Qt::transparent);
    QPainter painter(&mark);
    logo.render(&painter, QRectF({}, size));
    painter.end();
    brand->setPixmap(mark);
    auto *blank = button(bar, "new", tr("New"), QKeySequence::New);
    auto *load = button(bar, "open", tr("Open"), QKeySequence::Open);
    auto *store = button(bar, "save", tr("Save"), QKeySequence::Save);
    auto *copy = button(bar, "saveAs", tr("Save as"), QKeySequence("Ctrl+Shift+S"));
    bar->addSpacing(12);
    undo = button(bar, "undo", tr("Undo"), QKeySequence::Undo);
    redo = button(bar, "redo", tr("Redo"), QKeySequence::Redo);
    bar->addStretch();
    auto *language = new QComboBox;
    language->addItem("English", "en");
    language->addItem("简体中文", "zh_CN");
    language->setCurrentIndex(QLocale().language() == QLocale::Chinese ? 1 : 0);
    language->setAccessibleName(tr("Language"));
    language->setToolTip(tr("Choose the language for the next launch."));
    bar->addWidget(language);
    connect(language, &QComboBox::activated, this, [this, language] {
        QSettings settings;
        settings.setValue("language", language->currentData());
        settings.sync();
        if (settings.status() != QSettings::NoError)
            showNotice(tr("Could not save your language preference."), true);
        else
            showNotice(tr("GraphType will use %1 the next time it starts.").arg(language->currentText()));
    });
    exportButton = button(bar, "export", tr("Export SVG"), QKeySequence("Ctrl+E"));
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
    label(title, tr("Drawing source"), "heading");
    title->addStretch();
    const auto shortcut = QKeySequence("Ctrl+Return").toString(QKeySequence::NativeText);
    label(title, tr("Apply with %1").arg(shortcut), "summary");
    side->addLayout(title);
    source = new QPlainTextEdit;
    auto mono = QFontDatabase::systemFont(QFontDatabase::FixedFont);
    mono.setFamilies({"Cascadia Mono", "Menlo", "DejaVu Sans Mono", "Consolas", mono.family()});
    source->setFont(mono);
    new DrawingHighlighter(source->document());
    source->setPlaceholderText("A = (0, 0)\nB = (4, 0)\nM = midpoint(A, B)\ns = segment(A, B)\nc = circle(M, A)");
    source->setLineWrapMode(QPlainTextEdit::NoWrap);
    source->installEventFilter(this);
    side->addWidget(source, 5);
    auto *edit = new QHBoxLayout;
    restore = button(edit, "restore", tr("Revert source"));
    edit->addStretch();
    applyButton = button(edit, "apply", tr("Apply changes"));
    side->addLayout(edit);
    side->addSpacing(8);

    auto *objectTitle = new QHBoxLayout;
    label(objectTitle, tr("Objects"), "heading");
    objectTitle->addStretch();
    color = button(objectTitle, "color", tr("Color"));
    rename = button(objectTitle, "rename", tr("Rename"));
    rename->setToolTip(tr("Update all references and keep the object's style."));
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
    auto tool = [&](const QString &id, const QString &name, Canvas::Tool mode) {
        auto *action = button(tools, id, name);
        group->addButton(action);
        action->setCheckable(true);
        connect(action, &QPushButton::clicked, this, [this, mode] { canvas->setTool(mode); });
        return action;
    };
    auto *select = tool("select", tr("Select"), Canvas::Tool::Select);
    select->setChecked(true);
    auto *escape = new QShortcut(QKeySequence(Qt::Key_Escape), this);
    connect(escape, &QShortcut::activated, select, &QPushButton::click);
    tool("point", tr("Point"), Canvas::Tool::Point);
    tool("segment", tr("Segment"), Canvas::Tool::Segment);
    tool("midpoint", tr("Midpoint"), Canvas::Tool::Midpoint);
    tool("circle", tr("Circle"), Canvas::Tool::Circle);
    tools->addStretch();
    fit = button(tools, "fit", tr("Fit to canvas"));
    drawing->addLayout(tools);
    drawing->addWidget(canvas, 1);
    split->addWidget(workspace);
    split->setChildrenCollapsible(false);
    split->setStretchFactor(1, 1);
    split->setSizes({380, 820});

    auto *status = new QHBoxLayout;
    status->setContentsMargins(18, 9, 18, 9);
    notice = label(status, {}, "notice");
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
