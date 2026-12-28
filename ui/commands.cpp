#include "studio.h"
#include "canvas.h"
#include "icons.h"
#include "inspector.h"

#include <QActionGroup>
#include <QDialog>
#include <QGridLayout>
#include <QLabel>
#include <QMenu>
#include <QPushButton>
#include <QVBoxLayout>

namespace {
QString shortcutText(const QAction *action) {
    return action->shortcut().toString(QKeySequence::NativeText);
}

QString hint(const QAction *action, const QString &detail = {}) {
    QString text = action->text();
    if (!action->shortcut().isEmpty())
        text += "    " + shortcutText(action);
    if (!detail.isEmpty())
        text += "\n" + detail;
    return text;
}
}

// Keep the button's own presentation (for example, the current line number).
void Studio::bindButton(QPushButton *button, QAction *command) {
    button->setObjectName(command->objectName());
    auto sync = [button, command] {
        button->setEnabled(command->isEnabled());
        button->setToolTip(command->toolTip());
    };
    sync();
    connect(command, &QAction::changed, button, sync);
    connect(button, &QPushButton::clicked, command, &QAction::trigger);
}

void Studio::createCommands() {
    auto add = [this](const QString &id, const QString &label, QKeySequence key, auto slot,
                      QWidget *scope = nullptr) {
        auto *action = new QAction(label, this);
        action->setObjectName(id);
        action->setShortcut(key);
        action->setToolTip(hint(action));
        if (scope)
            action->setShortcutContext(Qt::WidgetWithChildrenShortcut);
        (scope ? scope : this)->addAction(action);
        connect(action, &QAction::triggered, this, slot);
        return action;
    };
    auto &c = commands;
    c.newFile = add("new", tr("New"), QKeySequence::New, [this] { newDrawing(); });
    c.open = add("open", tr("Open"), QKeySequence::Open, &Studio::open);
    c.save = add("save", tr("Save"), QKeySequence::Save, [this] { save(false); });
    c.saveAs = add("saveAs", tr("Save as"), QKeySequence("Ctrl+Shift+S"), [this] { save(true); });
    c.exportSvg = add("export", tr("Export SVG"), QKeySequence("Ctrl+E"), &Studio::exportSvg);
    c.exportSvg->setIcon(Icons::get(Icons::Export));
    c.undo = add("undo", tr("Undo"), QKeySequence::Undo, [this] { submit({{"op", "undo"}}); });
    c.redo = add("redo", tr("Redo"), QKeySequence::Redo, [this] { submit({{"op", "redo"}}); });
    c.undo->setIcon(Icons::get(Icons::Undo));
    c.redo->setIcon(Icons::get(Icons::Redo));
    c.sidebar = add("sidebar", tr("Show or hide the sidebar"), QKeySequence("Ctrl+B"), [this] {
        panel->setVisible(panel->isHidden());
        if (panel->isHidden())
            canvas->setFocus();
    });
    c.sidebar->setIcon(Icons::get(Icons::Panel));
    c.shortcuts = add("shortcuts", tr("Keyboard shortcuts"), QKeySequence("Ctrl+/"), &Studio::showShortcuts);
    c.palette = add("palette", tr("Command palette"), QKeySequence("Ctrl+Shift+P"), &Studio::showPalette);
    c.examples = add("examples", tr("Examples"), QKeySequence("Ctrl+Shift+O"), &Studio::showExamples);
    c.zoomIn = add("zoomIn", tr("Zoom in"), QKeySequence::ZoomIn, [this] { canvas->zoomBy(1.25); });
    c.zoomIn->setShortcuts({c.zoomIn->shortcut(), QKeySequence("Ctrl+=")});
    c.zoomOut = add("zoomOut", tr("Zoom out"), QKeySequence::ZoomOut, [this] { canvas->zoomBy(0.8); });
    c.resetView = add("resetView", tr("Show whole page"), QKeySequence("Ctrl+0"), [this] {
        canvas->resetView();
        canvas->setFocus();
    });
    c.resetLabel = add("resetLabel", tr("Restore automatic label position"), {}, [this] {
        submit({{"op", "label"}, {"name", panel->nameOf(panel->selectedId())}, {"offset", QJsonValue::Null}});
    });
    c.fit = add("fit", tr("Fit to canvas"), Qt::Key_F, [this] { submit({{"op", "fit"}}); }, canvas);
    c.fit->setIcon(Icons::get(Icons::Fit));

    auto *tools = new QActionGroup(this);
    auto tool = [&](const QString &id, const QString &label, Qt::Key key, Icons::Shape shape,
                    Canvas::Tool mode, const QString &detail) {
        auto *action = add(id, label, key, [this, mode] {
            canvas->setTool(mode);
            canvas->setFocus();
        }, canvas);
        action->setIcon(Icons::get(shape));
        action->setCheckable(true);
        action->setAutoRepeat(false);
        action->setStatusTip(detail);
        action->setToolTip(hint(action, detail));
        tools->addAction(action);
        c.tools.append(action);
        return action;
    };
    c.select = tool("select", tr("Select"), Qt::Key_V, Icons::Select, Canvas::Tool::Select,
                    tr("Select an object or drag a free point or label."));
    c.select->setChecked(true);
    tool("point", tr("Point"), Qt::Key_P, Icons::Point, Canvas::Tool::Point, tr("Click to place a free point."));
    tool("segment", tr("Segment"), Qt::Key_L, Icons::Segment, Canvas::Tool::Segment,
         tr("Choose the two endpoints in order."));
    tool("midpoint", tr("Midpoint"), Qt::Key_M, Icons::Midpoint, Canvas::Tool::Midpoint,
         tr("Choose two points to construct their midpoint."));
    tool("circle", tr("Circle"), Qt::Key_C, Icons::Circle, Canvas::Tool::Circle,
         tr("Choose the center, then a point on the circle."));
    tool("arrow", tr("Arrow"), Qt::Key_A, Icons::Arrow, Canvas::Tool::Arrow,
         tr("Choose the tail and tip of the arrow."));
    tool("formula", tr("Formula"), Qt::Key_T, Icons::Formula, Canvas::Tool::Formula,
         tr("Attach a LaTeX formula to a point, segment or arrow."));
    c.cancel = add("cancel", tr("Return to Select"), Qt::Key_Escape, [this] { commands.select->trigger(); });

    c.rename = add("rename", panel->editName->accessibleName(), Qt::Key_F2, [this] { panel->rename(); });
    c.rename->setIcon(panel->editName->icon());
    c.rename->setStatusTip(panel->editName->toolTip());
    c.color = add("color", panel->custom->accessibleName(), {}, [this] { panel->changeColor({}); });
    c.color->setIcon(panel->custom->icon());
    c.locate = add("locate", tr("Locate source"), Qt::Key_F4, [this] {
        panel->show();
        panel->locateSource();
    });
    c.locate->setIcon(Icons::get(Icons::Code));
    c.apply = add("apply", panel->apply->text(), QKeySequence("Ctrl+Return"), &Studio::apply, source);
    c.apply->setShortcuts({c.apply->shortcut(), QKeySequence("Ctrl+Enter")});
    c.restore = add("restore", panel->restore->text(), {}, [this] {
        source->setPlainText(document["source"].toString());
    });
    bindButton(panel->locate, c.locate);
    bindButton(panel->editName, c.rename);
    bindButton(panel->custom, c.color);
    bindButton(panel->apply, c.apply);
    bindButton(panel->restore, c.restore);

    source->setContextMenuPolicy(Qt::CustomContextMenu);
    connect(source, &QWidget::customContextMenuRequested, this, [this](QPoint pos) {
        auto *menu = source->createStandardContextMenu();
        menu->setAttribute(Qt::WA_DeleteOnClose);
        menu->addSeparator();
        menu->addActions({commands.apply, commands.restore});
        menu->popup(source->viewport()->mapToGlobal(pos));
    });
}

void Studio::updateCommands() {
    const bool draft = panel->hasDraft();
    const bool ready = !source->isReadOnly();
    const bool drawing = ready && !draft;
    const bool object = drawing && panel->selectedId() != 0;
    const auto finishDraft = tr("Apply or revert the source changes first.");
    auto enable = [&](QAction *action, bool enabled, const QString &reason = {}) {
        action->setEnabled(enabled);
        QString detail = action->statusTip();
        if (!enabled && ready)
            detail = draft ? finishDraft : reason;
        action->setToolTip(hint(action, detail));
    };
    auto &c = commands;
    for (auto *action : c.tools)
        enable(action, drawing);
    c.cancel->setEnabled(drawing);
    enable(c.fit, drawing && document.contains("frame"), tr("The drawing is already fitted."));
    enable(c.undo, drawing && canUndo, tr("Nothing to undo."));
    enable(c.redo, drawing && canRedo, tr("Nothing to redo."));
    // Don't let a dialog or layout change interrupt a drag before its release.
    c.open->setEnabled(ready);
    c.shortcuts->setEnabled(ready);
    c.palette->setEnabled(ready);
    c.examples->setEnabled(drawing);
    for (auto *action : {c.zoomIn, c.zoomOut, c.resetView})
        enable(action, drawing);
    const auto selected = document["objects"].toObject().value(panel->nameOf(panel->selectedId())).toObject();
    enable(c.resetLabel, object && selected.contains("offset"), tr("Drag a label to set its position."));
    enable(c.sidebar, drawing);
    enable(c.exportSvg, drawing);
    enable(c.rename, object);
    enable(c.color, object);
    enable(c.locate, object);
    for (auto *action : {c.apply, c.restore}) {
        action->setEnabled(ready && draft);
        action->setToolTip(hint(action, draft ? QString() : tr("No source changes to apply or revert.")));
    }
}

void Studio::showContextMenu(qint64 id, QPoint globalPosition) {
    if (!idle() || !canvas->isEnabled())
        return;
    canvas->setHover(0);
    panel->select(id);
    auto *menu = new QMenu(this);
    menu->setObjectName("drawingMenu");
    menu->setAttribute(Qt::WA_DeleteOnClose);
    const auto &c = commands;
    if (id) {
        menu->addActions({c.rename, c.color, c.locate});
        if (canvas->canLabel(id))
            menu->addAction(c.resetLabel);
    } else {
        menu->addActions(c.tools);
        menu->addSeparator();
        menu->addActions({c.resetView, c.fit, c.sidebar, c.palette});
    }
    menu->addSeparator();
    menu->addActions({c.undo, c.redo});
    menu->popup(globalPosition);
}

void Studio::showShortcuts() {
    auto *dialog = new QDialog(this);
    dialog->setAttribute(Qt::WA_DeleteOnClose);
    dialog->setObjectName("shortcutGuide");
    dialog->setWindowTitle(commands.shortcuts->text());
    auto *body = new QVBoxLayout(dialog);
    body->setContentsMargins(24, 20, 24, 18);
    auto *grid = new QGridLayout;
    grid->setHorizontalSpacing(20);
    grid->setVerticalSpacing(9);
    body->addLayout(grid);
    auto section = [&](int row, int column, const QString &heading, const QList<QAction *> &items) {
        auto *title = new QLabel(heading);
        title->setObjectName("shortcutHeading");
        grid->addWidget(title, row++, column, 1, 2);
        for (const auto *item : items) {
            auto *key = new QLabel(shortcutText(item));
            key->setObjectName("keycap");
            grid->addWidget(new QLabel(item->text()), row, column);
            grid->addWidget(key, row++, column + 1, Qt::AlignRight);
        }
    };
    const auto &c = commands;
    section(0, 0, tr("Document"), {c.newFile, c.open, c.save, c.saveAs, c.exportSvg, c.undo, c.redo});
    section(0, 2, tr("Canvas"), c.tools + QList<QAction *>{c.fit, c.cancel});
    const auto next = grid->rowCount();
    section(next, 0, tr("Object and source"), {c.rename, c.locate, c.apply});
    section(next, 2, tr("Workspace"), {c.sidebar, c.palette, c.examples, c.shortcuts});
    section(next + 4, 0, tr("View"), {c.zoomIn, c.zoomOut, c.resetView});
    auto *note = new QLabel(tr("Use single-letter shortcuts on the canvas. Scroll to zoom. Drag with Space or the middle button to pan."));
    note->setWordWrap(true);
    note->setObjectName("key");
    body->addWidget(note);
    auto *close = new QPushButton(tr("Close"));
    connect(close, &QPushButton::clicked, dialog, &QDialog::accept);
    body->addWidget(close, 0, Qt::AlignRight);
    dialog->open();
}
