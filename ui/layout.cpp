#include "studio.h"
#include "canvas/canvas.h"
#include "icons/icons.h"
#include "inspector.h"

#include <QActionGroup>
#include <QLabel>
#include <QLocale>
#include <QMenu>
#include <QPainter>
#include <QPushButton>
#include <QSettings>
#include <QToolTip>
#include <QSplitter>
#include <QSvgRenderer>
#include <QToolButton>
#include <QVBoxLayout>

namespace {
QPushButton *iconButton(QBoxLayout *row, const QString &id, const QString &label, const QIcon &icon) {
    auto *button = new QPushButton;
    button->setProperty("iconOnly", true);
    button->setObjectName(id);
    button->setAccessibleName(label);
    button->setIcon(icon);
    button->setIconSize({18, 18});
    button->setFixedSize(34, 34);
    button->setToolTip(label);
    row->addWidget(button);
    return button;
}

QLabel *brandImage(const QString &file, const QString &name, QSize size, qreal dpr) {
    QPixmap image(size * dpr);
    image.setDevicePixelRatio(dpr);
    image.fill(Qt::transparent);
    QPainter painter(&image);
    QSvgRenderer(file).render(&painter, QRectF({}, size));
    auto *label = new QLabel;
    label->setPixmap(image);
    label->setAccessibleName(name);
    return label;
}

void separator(QBoxLayout *row) {
    auto *line = new QFrame;
    line->setObjectName("separator");
    line->setFixedSize(1, 20);
    row->addSpacing(6);
    row->addWidget(line);
    row->addSpacing(6);
}
}

QWidget *Studio::createHeader() {
    auto *header = new QWidget;
    header->setObjectName("header");
    auto *row = new QHBoxLayout(header);
    row->setContentsMargins(16, 10, 16, 10);
    auto *left = new QHBoxLayout;
    left->setSpacing(4);
    row->addLayout(left, 1);
    left->addWidget(brandImage(":/texbrains.svg", "TeXBrains", {34, 34}, devicePixelRatioF()));
    left->addWidget(brandImage(":/wordmark.svg", "GraphType", {103, 27}, devicePixelRatioF()));
    separator(left);

    auto *file = new QPushButton(tr("File"));
    file->setObjectName("file");
    auto *menu = new QMenu(file);
    menu->addActions({commands.newFile, commands.open, commands.examples});
    menu->addSeparator();
    menu->addActions({commands.save, commands.saveAs, commands.exportDrawing, commands.print});
    menu->addSeparator();
    menu->addActions({commands.palette, commands.shortcuts});
    file->setMenu(menu);
    left->addWidget(file);
    for (auto *command : {commands.undo, commands.redo})
        bindButton(iconButton(left, command->objectName(), command->text(), command->icon()), command);
    left->addStretch();

    title = new QLabel;
    title->setObjectName("title");
    title->setTextFormat(Qt::PlainText);
    title->setAlignment(Qt::AlignCenter);
    row->addWidget(title);
    auto *right = new QHBoxLayout;
    right->setSpacing(4);
    row->addLayout(right, 1);
    right->addStretch();
    auto *language = iconButton(right, "language", tr("Language"), Icons::get(Icons::Language));
    auto *languages = new QMenu(language);
    auto *group = new QActionGroup(language);
    auto addLanguage = [&](const QString &text, const QString &code, QLocale::Language locale) {
        auto *action = languages->addAction(text);
        group->addAction(action);
        action->setCheckable(true);
        action->setChecked(QLocale().language() == locale);
        action->setData(code);
    };
    addLanguage("English", "en", QLocale::English);
    addLanguage("简体中文", "zh_CN", QLocale::Chinese);
    language->setMenu(languages);
    connect(group, &QActionGroup::triggered, this, [this](QAction *action) {
        QSettings settings;
        settings.setValue("language", action->data());
        settings.sync();
        if (settings.status() != QSettings::NoError)
            showNotice(tr("Could not save your language preference."), true);
        else
            showNotice(tr("GraphType will use %1 the next time it starts.").arg(action->text()));
    });
    auto *side = commands.sidebar;
    bindButton(iconButton(right, side->objectName(), side->text(), side->icon()), side);
    separator(right);
    auto *exportButton = new QPushButton(commands.exportDrawing->icon(), commands.exportDrawing->text());
    bindButton(exportButton, commands.exportDrawing);
    right->addWidget(exportButton);
    return header;
}

QWidget *Studio::createTools() {
    auto *rail = new QWidget;
    rail->setObjectName("tools");
    auto *tools = new QVBoxLayout(rail);
    tools->setContentsMargins(7, 14, 8, 10);
    tools->setSpacing(4);
    auto addTool = [&](QAction *command) {
        auto *button = new QToolButton;
        button->setDefaultAction(command);
        button->setObjectName(command->objectName());
        button->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        button->setIconSize({21, 21});
        button->setSizePolicy(QSizePolicy::MinimumExpanding, QSizePolicy::Preferred);
        button->setMinimumHeight(44);
        button->setMaximumHeight(53);
        tools->addWidget(button, 1);
        return button;
    };
    for (auto *command : commands.tools)
        addTool(command);
    for (auto *menu : {commands.constructions, commands.marks}) {
        const bool construct = menu == commands.constructions;
        menu->setObjectName("drawingMenu");
        menu->setToolTipsVisible(true);
        auto *group = menu->menuAction();
        const auto icon = Icons::get(construct ? Icons::Intersect : Icons::Angle);
        group->setIcon(icon);
        group->setCheckable(true);
        group->setObjectName(construct ? "constructions" : "marks");
        auto *button = addTool(group);
        button->setPopupMode(QToolButton::InstantPopup);
        for (auto *action : menu->actions()) {
            connect(action, &QAction::toggled, group, [group, action, icon](bool checked) {
                group->setChecked(checked);
                group->setIcon(checked ? action->icon() : icon);
                group->setStatusTip(checked ? action->text() : QString());
            });
        }
    }
    tools->addStretch(0);
    return rail;
}

Studio::Studio() {
    setObjectName("studio");
    resize(1200, 800);
    auto *layout = new QVBoxLayout(this);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(0);
    canvas = new Canvas(this);
    panel = new Inspector(this);
    source = panel->source;
    source->installEventFilter(this);
    createCommands();
    layout->addWidget(createHeader());

    auto *body = new QHBoxLayout;
    body->setSpacing(0);
    body->addWidget(createTools());
    auto *split = new QSplitter;
    split->addWidget(canvas);
    split->addWidget(panel);
    split->setChildrenCollapsible(false);
    split->setStretchFactor(0, 1);
    split->setSizes({800, 336});
    body->addWidget(split, 1);
    layout->addLayout(body, 1);

    auto *footer = new QWidget;
    footer->setObjectName("footer");
    auto *status = new QHBoxLayout(footer);
    status->setContentsMargins(16, 4, 14, 4);
    notice = new QLabel;
    notice->setObjectName("notice");
    notice->setTextFormat(Qt::PlainText);
    notice->setWordWrap(true);
    status->addWidget(notice, 1);
    summary = new QLabel;
    summary->setObjectName("summary");
    status->addWidget(summary);
    separator(status);
    auto *zoom = new QPushButton("100%");
    zoom->setAccessibleName(commands.resetView->text());
    bindButton(zoom, commands.resetView);
    connect(canvas, &Canvas::zoomChanged, zoom, [zoom](double factor) {
        zoom->setText(QString::number(qRound(factor * 100)) + "%");
    });
    status->addWidget(zoom);
    auto *fit = new QPushButton(commands.fit->icon(), commands.fit->text());
    bindButton(fit, commands.fit);
    status->addWidget(fit);
    layout->addWidget(footer);

    connect(canvas, &Canvas::toolChanged, this, &Studio::updateControls);
    connect(canvas, &Canvas::add, this, &Studio::addObject);
    connect(canvas, &Canvas::moved, this, [this](const QString &name, double x, double y, bool preview) {
        queueDrag({{"op", "move"}, {"name", name}, {"x", x}, {"y", y}}, preview);
    });
    connect(canvas, &Canvas::labelMoved, this, [this](const QString &name, double dx, double dy, bool preview) {
        queueDrag({{"op", "label"}, {"name", name}, {"offset", QJsonArray{dx, dy}}}, preview);
    });
    connect(canvas, &Canvas::annotationRequested, this, &Studio::addAnnotation);
    connect(canvas, &Canvas::selected, panel, &Inspector::select);
    connect(panel, &Inspector::selectionChanged, canvas, &Canvas::setSelection);
    connect(panel, &Inspector::editRequested, this, [this](const QJsonObject &cmd) { submit(cmd); });
    connect(canvas, &Canvas::hoverChanged, this, [this](qint64 id) {
        if (QToolTip::isVisible())
            QToolTip::hideText();
        canvas->setToolTip(panel->objectTip(id));
    });
    connect(panel, &Inspector::hoverRequested, canvas, &Canvas::setHover);
    connect(canvas, &Canvas::contextRequested, this, &Studio::showContextMenu);
    connect(panel, &Inspector::contextRequested, this, &Studio::showContextMenu);
    connect(panel, &Inspector::selectionChanged, this, &Studio::updateCommands);
    connect(source, &QPlainTextEdit::textChanged, this, &Studio::updateControls);

    setWindowTitle("GraphType");
    setEnabled(false);
    submit({{"op", "inspect"}}, [this](bool ok) {
        if (ok) {
            saved = document;
            setEnabled(true);
            canvas->setFocus();
            updateControls();
        }
    });
}
