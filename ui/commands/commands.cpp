#include "studio.h"
#include "canvas/canvas.h"
#include "icons/icons.h"
#include "inspector.h"
#include "file_association.h"
#include "diagnostics.h"
#include "publication_destination.h"
#include "window_placement.h"
#include <QDesktopServices>
#include <QDir>
#include <QFileDialog>
#include <QSaveFile>
#include <QUrl>

#include <QActionGroup>
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QDialog>
#include <QGridLayout>
#include <QScrollArea>
#include <QScrollBar>
#include <QScreen>
#include <QResizeEvent>
#include <QStyle>
#include <QWindow>
#include <QLabel>
#include <QMenu>
#include <QMessageBox>
#include <QPushButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <type_traits>

namespace {
QString shortcutText(const QAction *action) {
    return action->shortcut().toString(QKeySequence::NativeText);
}

// Each column owns its own sections and rows. The old single shared grid
// accidentally placed later headings onto rows occupied by another section.
class ShortcutGuide final : public QDialog {
public:
    ShortcutGuide(QWidget *parent, const QString &title, const QString &note, const QString &closeText)
        : QDialog(parent) {
        setObjectName("shortcutGuide");
        setWindowTitle(title);
        setAttribute(Qt::WA_DeleteOnClose);
        auto *body = new QVBoxLayout(this);
        body->setContentsMargins(14, 14, 14, 12);
        body->setSpacing(10);
        scroll = new QScrollArea;
        scroll->setObjectName("shortcutScroll");
        scroll->setAccessibleName(title);
        scroll->setFocusPolicy(Qt::StrongFocus);
        scroll->setWidgetResizable(true);
        scroll->setFrameShape(QFrame::NoFrame);
        scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAsNeeded);
        scroll->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
        content = new QWidget;
        content->setObjectName("shortcutColumns");
        columns = new QBoxLayout(QBoxLayout::LeftToRight, content);
        columns->setContentsMargins(0, 0, 8, 0);
        columns->setSpacing(18);
        for (int i = 0; i < 2; ++i) {
            auto *column = new QWidget;
            auto *stack = new QVBoxLayout(column);
            stack->setContentsMargins(0, 0, 0, 0);
            stack->setSpacing(12);
            stacks[i] = stack;
            columns->addWidget(column, 1);
        }
        scroll->setWidget(content);
        body->addWidget(scroll, 1);

        auto *footer = new QHBoxLayout;
        footer->setSpacing(12);
        auto *message = new QLabel(note);
        message->setTextFormat(Qt::PlainText);
        message->setWordWrap(true);
        message->setObjectName("key");
        message->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
        footer->addWidget(message, 1);
        auto *close = new QPushButton(closeText);
        close->setObjectName("shortcutClose");
        close->setProperty("uiRole", "primary");
        close->setDefault(true);
        connect(close, &QPushButton::clicked, this, &QDialog::accept);
        footer->addWidget(close, 0, Qt::AlignBottom);
        body->addLayout(footer);
    }

    // Store all aliases as shown by the actual registered QAction, including
    // native platform key text. Commands without shortcuts are omitted.
    void section(int column, const QString &heading, const QList<QAction *> &actions,
                 const QList<QPair<QString, QString>> &gestures = {}) {
        auto *group = new QWidget;
        group->setObjectName("shortcutSection");
        group->setAccessibleName(heading);
        auto *grid = new QGridLayout(group);
        grid->setContentsMargins(2, 0, 2, 0);
        grid->setHorizontalSpacing(10);
        grid->setVerticalSpacing(3);
        grid->setColumnStretch(0, 1);
        auto *title = new QLabel(heading);
        title->setObjectName("shortcutHeading");
        title->setTextFormat(Qt::PlainText);
        title->setWordWrap(true);
        grid->addWidget(title, 0, 0, 1, 2);
        int row = 1;
        auto add = [&](const QString &description, const QString &keys, const QString &id) {
            auto *name = new QLabel(description);
            name->setObjectName("shortcutDescription");
            name->setTextFormat(Qt::PlainText);
            name->setWordWrap(true);
            name->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Preferred);
            auto *key = new QLabel(keys);
            key->setObjectName("keycap");
            key->setTextFormat(Qt::PlainText);
            key->setWordWrap(true);
            key->setAlignment(Qt::AlignRight | Qt::AlignVCenter);
            key->setTextInteractionFlags(Qt::TextSelectableByMouse);
            key->setProperty("shortcutAction", id);
            grid->addWidget(name, row, 0, Qt::AlignVCenter);
            grid->addWidget(key, row++, 1, Qt::AlignRight | Qt::AlignVCenter);
        };
        for (const auto *action : actions) {
            if (!action || !action->isVisible() || listed.contains(action)) continue;
            QStringList keys;
            for (const auto &shortcut : action->shortcuts()) {
                const auto text = shortcut.toString(QKeySequence::NativeText);
                if (!text.isEmpty() && !keys.contains(text)) keys.append(text);
            }
            if (keys.isEmpty()) continue;
            listed.insert(action);
            add(action->text(), keys.join('\n'), action->objectName());
        }
        for (const auto &[description, keys] : gestures)
            add(description, keys, {});
        if (row == 1) {
            delete group;
            return;
        }
        stacks[column]->addWidget(group);
    }

    void remaining(const QList<QAction *> &actions, const QString &heading) {
        section(1, heading, actions);
    }

    void present() {
        for (auto *stack : stacks) stack->addStretch();
        // Set the transient window's screen before showing, then use its
        // realized decoration margins to center its client area safely.
        (void)winId();
        if (auto *screen = parentWidget()->screen(); screen && windowHandle())
            windowHandle()->setScreen(screen);
        if (windowHandle()) {
            connect(windowHandle(), &QWindow::screenChanged, this, [this](QScreen *screen) {
                watch(screen);
                fit(false);
            });
        }
        watch(screen());
        fit(true);
        open();
        fit(true);
        scroll->setFocus(Qt::OtherFocusReason);
    }

protected:
    void resizeEvent(QResizeEvent *event) override {
        QDialog::resizeEvent(event);
        if (!columns) return;
        // Using the dialog width (rather than fluctuating scrollbar width)
        // avoids oscillating between layouts when a scrollbar appears.
        columns->setDirection(width() >= 720 ? QBoxLayout::LeftToRight : QBoxLayout::TopToBottom);
    }

private:
    void watch(QScreen *screen) {
        QObject::disconnect(screenConnection);
        if (screen)
            screenConnection = connect(screen, &QScreen::availableGeometryChanged, this,
                                       [this](const QRect &) { fit(false); });
    }

    void fit(bool center) {
        auto *display = windowHandle() ? windowHandle()->screen() : parentWidget()->screen();
        if (!display) display = QGuiApplication::primaryScreen();
        if (!display) return;
        const auto available = display->availableGeometry();
        if (!available.isValid()) return;
        auto frame = windowHandle() ? windowHandle()->frameMargins() : QMargins();
        // Some platforms report zero frame margins before the window is mapped.
        if (frame.top() == 0)
            frame.setTop(std::max(24, style()->pixelMetric(QStyle::PM_TitleBarHeight)));
        frame += QMargins(8, 8, 8, 8);
        auto space = available.marginsRemoved(frame);
        if (!space.isValid()) { frame = {}; space = available; }
        setMinimumSize(0, 0);
        setMaximumSize(space.size());
        setMinimumSize(QSize(280, 160).boundedTo(space.size()));
        const auto desired = center ? QSize(820, 620) : size();
        setGeometry(WindowPlacement::geometry(available, frame, desired, center ? QRect() : geometry()));
    }

    QScrollArea *scroll = nullptr;
    QWidget *content = nullptr;
    QBoxLayout *columns = nullptr;
    QVBoxLayout *stacks[2]{};
    QSet<const QAction *> listed;
    QMetaObject::Connection screenConnection;
};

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
void Studio::bindButton(QAbstractButton *button, QAction *command) {
    button->setObjectName(command->objectName());
    auto sync = [button, command] {
        button->setEnabled(command->isEnabled());
        button->setToolTip(command->toolTip());
        if (button->property("iconOnly").toBool())
            button->setAccessibleName(command->text());
    };
    sync();
    connect(command, &QAction::changed, button, sync);
    connect(button, &QAbstractButton::clicked, command, &QAction::trigger);
}

void Studio::createCommands() {
    auto add = [this](const QString &id, auto label, QKeySequence key, auto slot,
                      QWidget *scope = nullptr) {
        auto *action = new QAction(this);
        if constexpr (std::is_convertible_v<decltype(label), const char *>) {
            action->setProperty("translationSource", QString::fromUtf8(label));
            action->setText(tr(label));
        } else {
            action->setText(label);
        }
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
    c.newFile = add("new", QT_TR_NOOP("New"), QKeySequence::New, [this] { newDrawing(); });
    c.open = add("open", QT_TR_NOOP("Open"), QKeySequence::Open, &Studio::open);
    c.appendDrawing = add("appendDrawing", QT_TR_NOOP("Append drawing…"), {}, &Studio::chooseAppendDrawing);
    c.appendDrawing->setProperty("translationDetail", QString::fromUtf8(QT_TR_NOOP("Merge a native drawing as new editable objects.")));
    c.appendDrawing->setStatusTip(tr("Merge a native drawing as new editable objects."));
    c.fileAssociation = add("fileAssociation", QT_TR_NOOP("Register .gtype file type…"), {}, &Studio::registerFileAssociation);
    c.fileAssociation->setVisible(FileAssociation::supported());
    c.recover = add("recover", QT_TR_NOOP("Recover drawings…"), {}, [this] { showRecovery(false); });
    c.save = add("save", QT_TR_NOOP("Save"), QKeySequence::Save, [this] { save(false); });
    c.saveAs = add("saveAs", QT_TR_NOOP("Save as"), QKeySequence("Ctrl+Shift+S"), [this] { save(true); });
    c.exportDrawing = add("export", QT_TR_NOOP("Export"), QKeySequence("Ctrl+E"), &Studio::exportDrawing);
    c.exportDrawing->setIcon(Icons::get(Icons::Export));
    c.print = add("print", QT_TR_NOOP("Print preview…"), QKeySequence::Print, &Studio::printDrawing);
    c.publicationScale = add("publicationScale", QT_TR_NOOP("Document scale"), {}, &Studio::editPublicationScale);
    c.publicationScale->setProperty("translationDetail", QString::fromUtf8(QT_TR_NOOP("Set the document model unit and physical publication scale.")));
    c.publicationScale->setStatusTip(tr("Set the document model unit and physical publication scale."));
    c.mathFont = add("mathFont", QT_TR_NOOP("Math font"), {}, &Studio::editMathFont);
    c.mathFont->setProperty("translationDetail", QString::fromUtf8(QT_TR_NOOP("Choose the mathematical font for this drawing.")));
    c.mathFont->setStatusTip(tr("Choose the mathematical font for this drawing."));
    c.restart = add("restartEngine", QT_TR_NOOP("Restart drawing engine…"), {}, [this] {
        if (canUndo || canRedo) {
            QMessageBox dialog(QMessageBox::Question, commands.restart->text(),
                               tr("Restart the engine and clear drawing undo and redo history?"),
                               QMessageBox::NoButton, this);
            dialog.setOption(QMessageBox::Option::DontUseNativeDialog);
            auto *restart = dialog.addButton(tr("Restart"), QMessageBox::AcceptRole);
            dialog.setDefaultButton(dialog.addButton(tr("Cancel"), QMessageBox::RejectRole));
            connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
            dialog.exec();
            if (dialog.clickedButton() != restart)
                return;
        }
        session.restart();
    });
    c.diagnosticCenter = add("diagnosticsCenter", QT_TR_NOOP("Diagnostics center"), {}, &Studio::showDiagnostics);
    c.openLogs = add("openLogs", QT_TR_NOOP("Open diagnostic logs"), {}, [this] {
        const auto root = Diagnostics::directory();
        if (root.isEmpty() || !QDir().mkpath(root) || !QDesktopServices::openUrl(QUrl::fromLocalFile(root)))
            showNotice(tr("Could not open the diagnostic log directory."), true);
    });
    c.exportLogs = add("exportLogs", QT_TR_NOOP("Export diagnostic bundle"), {}, [this] {
        QFileDialog dialog(this, tr("Export diagnostic bundle"), "GraphType-diagnostics.jsonl",
                           tr("Diagnostic logs (*.jsonl)"));
        dialog.setOption(QFileDialog::DontUseNativeDialog);
        dialog.setAcceptMode(QFileDialog::AcceptSave);
        dialog.setDefaultSuffix("jsonl");
        if (dialog.exec() != QDialog::Accepted || dialog.selectedFiles().isEmpty())
            return;
        const auto filename = dialog.selectedFiles().first();
        QStringList protectedPaths{path, recoveredFrom.value_or(QString())};
        // Never replace a live or rotated operational log with a support bundle.
        const QDir logs(Diagnostics::directory());
        for (int i = 0; i < 5; ++i)
            protectedPaths.append(logs.filePath(QString("events-%1.jsonl").arg(i)));
        const auto target = DocumentIo::canonicalTarget(filename);
        auto allowed = [&] {
            return PublicationDestination::checkTarget(filename, ".jsonl", protectedPaths, target) ==
                   PublicationDestination::Result::Allowed;
        };
        if (!allowed()) {
            showNotice(tr("Choose a safe .jsonl destination for the diagnostic bundle."), true);
            return;
        }
        QByteArray bytes;
        if (!Diagnostics::bundle(bytes)) {
            showNotice(tr("Diagnostic logs are unavailable or busy. Try again later."), true);
            return;
        }
        QSaveFile file(target);
        file.setDirectWriteFallback(false);
        if (!allowed() || !file.open(QIODevice::WriteOnly) ||
            file.write(bytes) != bytes.size() || !allowed() || !file.commit()) {
            showNotice(tr("Could not save the diagnostic bundle."), true);
            return;
        }
        showNotice(tr("Diagnostic bundle saved. Review it before sharing."));
    });
    c.undo = add("undo", QT_TR_NOOP("Undo"), QKeySequence::Undo, [this] { session.submit({{"op", "undo"}}); });
    c.redo = add("redo", QT_TR_NOOP("Redo"), QKeySequence::Redo, [this] { session.submit({{"op", "redo"}}); });
    c.undo->setIcon(Icons::get(Icons::Undo));
    c.redo->setIcon(Icons::get(Icons::Redo));
    c.sidebar = add("sidebar", QT_TR_NOOP("Show or hide the sidebar"), QKeySequence("Ctrl+B"), [this] {
        panel->setVisible(panel->isHidden());
        if (panel->isHidden())
            canvas->setFocus();
    });
    c.sidebar->setIcon(Icons::get(Icons::Panel));
    c.shortcuts = add("shortcuts", QT_TR_NOOP("Keyboard shortcuts"), QKeySequence("Ctrl+/"), &Studio::showShortcuts);
    c.palette = add("palette", QT_TR_NOOP("Command palette"), QKeySequence("Ctrl+Shift+P"), &Studio::showPalette);
    c.examples = add("examples", QT_TR_NOOP("Examples"), QKeySequence("Ctrl+Shift+O"), &Studio::showExamples);
    c.math = add("math", QT_TR_NOOP("Math…"), QKeySequence("Ctrl+Shift+M"), &Studio::showMathDialog);
    c.math->setIcon(Icons::get(Icons::Axis));
    c.math->setProperty("translationDetail", QString::fromUtf8(QT_TR_NOOP("Create a scalar, coordinate system or function plot.")));
    c.math->setStatusTip(tr("Create a scalar, coordinate system or function plot."));
    c.zoomIn = add("zoomIn", QT_TR_NOOP("Zoom in"), QKeySequence::ZoomIn, [this] { canvas->zoomBy(1.25); });
    c.zoomIn->setShortcuts({c.zoomIn->shortcut(), QKeySequence("Ctrl+=")});
    c.zoomOut = add("zoomOut", QT_TR_NOOP("Zoom out"), QKeySequence::ZoomOut, [this] { canvas->zoomBy(0.8); });
    c.resetView = add("resetView", QT_TR_NOOP("Reset view"), QKeySequence("Ctrl+0"), [this] {
        canvas->resetView();
        canvas->setFocus();
    });
    c.resetLabel = add("resetLabel", QT_TR_NOOP("Restore automatic label position"), {}, [this] {
        QJsonArray edits;
        const auto items = document["objects"].toObject();
        for (const auto &name : panel->selectedNames())
            if (items.value(name).toObject().contains("offset"))
                edits.append(QJsonObject{{"op", "label"}, {"name", name}, {"offset", QJsonValue::Null}});
        if (edits.size() == 1)
            session.submit(edits.first().toObject());
        else if (!edits.isEmpty())
            session.submit({{"op", "batch"}, {"edits", edits}});
    });
    c.fit = add("fit", QT_TR_NOOP("Fit paper composition"), QKeySequence("Shift+F"), [this] { session.submit({{"op", "fit"}}); }, canvas);
    c.fitView = add("fitView", QT_TR_NOOP("Fit drawing view"), Qt::Key_F, [this] {
        canvas->fitView();
        canvas->setFocus();
    }, canvas);
    c.fitView->setIcon(Icons::get(Icons::Fit));
    c.paperPreview = add("paperPreview", QT_TR_NOOP("Paper preview"), QKeySequence("Ctrl+Shift+F"), [this](bool checked) {
        canvas->setPaperPreview(checked);
        canvas->setFocus();
    });
    c.paperPreview->setCheckable(true);
    c.paperPreview->setIcon(Icons::get(Icons::Paper));
    c.fit->setIcon(Icons::get(Icons::Fit));

    auto *tools = new QActionGroup(this);
    auto tool = [&](const QString &id, const char *label, QKeySequence key, Icons::Shape shape,
                    Canvas::Tool mode, const char *detail, QMenu *menu = nullptr) {
        auto *action = add(id, label, key, [this, mode] {
            canvas->setTool(mode);
            canvas->setFocus();
        }, canvas);
        action->setIcon(Icons::get(shape));
        action->setCheckable(true);
        action->setAutoRepeat(false);
        action->setProperty("translationDetail", QString::fromUtf8(detail));
        action->setStatusTip(tr(detail));
        action->setToolTip(hint(action, action->statusTip()));
        tools->addAction(action);
        if (menu)
            menu->addAction(action);
        else
            c.tools.append(action);
        return action;
    };
    c.select = tool("select", QT_TR_NOOP("Select"), Qt::Key_V, Icons::Select, Canvas::Tool::Select,
                    QT_TR_NOOP("Select an object or drag a free point or label."));
    c.select->setChecked(true);
    tool("point", QT_TR_NOOP("Point"), Qt::Key_P, Icons::Point, Canvas::Tool::Point, QT_TR_NOOP("Click empty space to place a point, or click an existing point to reuse it."));
    tool("segment", QT_TR_NOOP("Segment"), Qt::Key_L, Icons::Segment, Canvas::Tool::Segment,
         QT_TR_NOOP("Click two endpoints or drag to draw a segment."));
    tool("midpoint", QT_TR_NOOP("Midpoint"), Qt::Key_M, Icons::Midpoint, Canvas::Tool::Midpoint,
         QT_TR_NOOP("Choose a segment or two points."));
    tool("circle", QT_TR_NOOP("Circle"), Qt::Key_C, Icons::Circle, Canvas::Tool::Circle,
         QT_TR_NOOP("Click center and radius point, or drag to draw a circle."));
    tool("arrow", QT_TR_NOOP("Arrow"), Qt::Key_A, Icons::Arrow, Canvas::Tool::Arrow,
         QT_TR_NOOP("Click tail and tip, or drag to draw an arrow."));
    tool("formula", QT_TR_NOOP("Formula"), Qt::Key_T, Icons::Formula, Canvas::Tool::Formula,
         QT_TR_NOOP("Place a LaTeX formula on empty space or attach it to a point or edge."));
    tool("text", QT_TR_NOOP("Text"), Qt::Key_N, Icons::Text, Canvas::Tool::Text,
         QT_TR_NOOP("Place multiline text on empty space or attach it to a point or edge."));
    c.constructions = new QMenu(tr("Construct"), this);
    tool("polyline", QT_TR_NOOP("Free path"), {}, Icons::Polyline, Canvas::Tool::Polyline,
         QT_TR_NOOP("Click nodes; 1 line, 2 quadratic, 3 cubic. Enter or double-click finishes the path."), c.constructions);
    tool("polygon", QT_TR_NOOP("Closed path"), {}, Icons::Polygon, Canvas::Tool::Polygon,
         QT_TR_NOOP("Click nodes; 1 line, 2 quadratic, 3 cubic. Click start or Enter closes the contour."), c.constructions);
    tool("quadraticBezier", QT_TR_NOOP("Quadratic Bezier"), {}, Icons::Bezier, Canvas::Tool::QuadraticBezier,
         QT_TR_NOOP("Click start, control point and endpoint."), c.constructions);
    tool("cubicBezier", QT_TR_NOOP("Cubic Bezier"), {}, Icons::Bezier, Canvas::Tool::CubicBezier,
         QT_TR_NOOP("Click start, two control points and endpoint."), c.constructions);
    tool("triangle", QT_TR_NOOP("Triangle"), {}, Icons::Polygon, Canvas::Tool::Triangle,
         QT_TR_NOOP("Click three vertices, reusing points or placing new ones."), c.constructions);
    tool("incircle", QT_TR_NOOP("Incircle"), {}, Icons::Circle, Canvas::Tool::Incircle,
         QT_TR_NOOP("Choose a triangle or three vertices."), c.constructions);
    tool("circumcircle", QT_TR_NOOP("Circumcircle"), {}, Icons::Circle, Canvas::Tool::Circumcircle,
         QT_TR_NOOP("Choose a triangle or three vertices."), c.constructions);
    tool("perpendicularbisector", QT_TR_NOOP("Perpendicular bisector"), {}, Icons::Bisector, Canvas::Tool::PerpendicularBisector,
         QT_TR_NOOP("Choose a segment or two points."), c.constructions);
    tool("line", QT_TR_NOOP("Line"), {}, Icons::Line, Canvas::Tool::Line,
         QT_TR_NOOP("Click two points or drag to draw an infinite line."), c.constructions);
    tool("intersect", QT_TR_NOOP("Intersection"), {}, Icons::Intersect, Canvas::Tool::Intersect,
         QT_TR_NOOP("Choose two lines, segments, arrows or circles. Shift-click the second for the other intersection."),
         c.constructions);
    tool("foot", QT_TR_NOOP("Foot of perpendicular"), {}, Icons::Foot, Canvas::Tool::Foot,
         QT_TR_NOOP("Project a point onto a line, segment or arrow."), c.constructions);
    tool("parallel", QT_TR_NOOP("Parallel line"), {}, Icons::Parallel, Canvas::Tool::Parallel,
         QT_TR_NOOP("Choose a point and a reference line in either order."), c.constructions);
    tool("perpendicular", QT_TR_NOOP("Perpendicular line"), {}, Icons::Perpendicular, Canvas::Tool::Perpendicular,
         QT_TR_NOOP("Choose a point and a reference line in either order."), c.constructions);
    tool("bisector", QT_TR_NOOP("Angle bisector"), {}, Icons::Bisector, Canvas::Tool::Bisector,
         QT_TR_NOOP("Choose three points or two segments sharing a vertex."), c.constructions);
    tool("linebisector", QT_TR_NOOP("Line angle bisector"), {}, Icons::Bisector, Canvas::Tool::LineBisector,
         QT_TR_NOOP("Choose two directed lines, segments or arrows. Shift-click the second for the other bisector."), c.constructions);
    tool("tangent", QT_TR_NOOP("Tangent"), {}, Icons::Tangent, Canvas::Tool::Tangent,
         QT_TR_NOOP("Choose a point and a circle in either order. Shift selects the other tangent."), c.constructions);
    c.marks = new QMenu(tr("Marks"), this);
    tool("measureDrawing", QT_TR_NOOP("Measure object"), {}, Icons::Measure, Canvas::Tool::Measure,
         QT_TR_NOOP("Click a point, edge, angle, circle or triangle to add a dynamic measurement."), c.marks);
    tool("distanceDrawing", QT_TR_NOOP("Measure distance"), {}, Icons::Measure, Canvas::Tool::Distance,
         QT_TR_NOOP("Choose two points to measure their distance."), c.marks);
    tool("angle", QT_TR_NOOP("Angle arc"), {}, Icons::Angle, Canvas::Tool::Angle,
         QT_TR_NOOP("Choose three points or two segments sharing a vertex."), c.marks);
    tool("rightangle", QT_TR_NOOP("Right angle"), {}, Icons::RightAngle, Canvas::Tool::RightAngle,
         QT_TR_NOOP("Choose three points or two segments sharing a vertex."), c.marks);
    tool("ticks", QT_TR_NOOP("Length ticks"), {}, Icons::Ticks, Canvas::Tool::Ticks,
         QT_TR_NOOP("Add tick marks to a segment or arrow."), c.marks);
    tool("parallelmark", QT_TR_NOOP("Parallel marks"), {}, Icons::ParallelMark, Canvas::Tool::ParallelMark,
         QT_TR_NOOP("Add parallel marks to a segment or arrow."), c.marks);
    c.cancel = add("cancel", QT_TR_NOOP("Return to Select"), Qt::Key_Escape, [this] { commands.select->trigger(); });

    c.rename = add("rename", panel->editName->accessibleName(), Qt::Key_F2, [this] { panel->rename(); });
    c.rename->setIcon(panel->editName->icon());
    c.rename->setStatusTip(panel->editName->toolTip());
    c.color = add("color", panel->custom->accessibleName(), {}, [this] { panel->changeColor({}); });
    c.color->setIcon(panel->custom->icon());
    c.style = add("style", panel->editStyleButton->accessibleName(), {}, [this] { panel->editStyle(); });
    c.style->setIcon(panel->editStyleButton->icon());
    c.addMeasurement = add("addMeasurement", panel->addMeasurement->accessibleName(), {}, [this] {
        submitDrawing({{"op","draw"},{"mode","measure"},
            {"points",QJsonArray{QJsonObject{{"id",panel->selectedId()}}}}});
    });
    c.addMeasurement->setIcon(panel->addMeasurement->icon());
    c.addMeasurement->setStatusTip(tr("Show length, radius, angle, area or coordinates on the drawing. The label updates as you drag."));
    c.visibility = add("visibility", QT_TR_NOOP("Hide object"), {}, [this] {
        panel->setSelectedVisibility(panel->visibleCheck->checkState() != Qt::Checked);
    });
    c.pointLabel = add("pointLabel", QT_TR_NOOP("Hide point name"), {}, [this] {
        panel->setSelectedPointName(panel->pointLabelCheck->checkState() != Qt::Checked);
    });
    c.lock = add("lock", QT_TR_NOOP("Lock object"), {}, [this] {
        panel->setSelectedLock(panel->lockedCheck->checkState() != Qt::Checked);
    });
    createSelectionCommands();
    c.dependents = add("dependents", QT_TR_NOOP("Check dependencies"), {}, [this] {
        checkDependencies(DependencyAction::Inspect);
    });
    c.deleteObject = add("deleteObject", QT_TR_NOOP("Delete object"), QKeySequence::Delete, [this] {
        checkDependencies(DependencyAction::Delete);
    }, canvas);
    c.deleteObject->setAutoRepeat(false);
    panel->objects->addAction(c.deleteObject);
    c.copy = add("copyObjects", QT_TR_NOOP("Copy objects"), QKeySequence::Copy, &Studio::copySelection, canvas);
    c.paste = add("pasteObjects", QT_TR_NOOP("Paste objects"), QKeySequence::Paste, &Studio::pasteSelection, canvas);
    panel->objects->addActions({c.copy,c.paste});
    c.selectAll = add("selectAllObjects", QT_TR_NOOP("Select all visible objects"), QKeySequence::SelectAll, [this] {
        const auto ids = canvas->visibleObjectIds();
        panel->selectMany(ids, ids.value(0));
    }, canvas);
    c.arrangeMenu = new QMenu(tr("Align and distribute"), this);
    c.arrangeMenu->setObjectName("arrangeMenu");
    c.arrangeMenu->setToolTipsVisible(true);
    auto arrange = [&](const QString &id, const char *label, const QString &mode, int minimum) {
        auto *action = add(id, label, {}, [this, mode] {
            session.submit({{"op", "arrange"}, {"names", QJsonArray::fromStringList(panel->selectedNames())},
                            {"mode", mode}});
        });
        const auto detail = mode.endsWith("_gaps") ? QT_TR_NOOP("Evenly space gaps between object edges.")
            : minimum == 3 ? QT_TR_NOOP("Evenly space object centers.")
                           : QT_TR_NOOP("Align finite objects by their bounds.");
        action->setProperty("translationDetail", QString::fromUtf8(detail));
        action->setProperty("arrangementMinimum", minimum);
        action->setStatusTip(tr(detail));
        c.arrangements.append(action);
        c.arrangeMenu->addAction(action);
    };
    arrange("alignLeft", QT_TR_NOOP("Align left"), "left", 2);
    arrange("alignHCenter", QT_TR_NOOP("Align horizontal centers"), "hcenter", 2);
    arrange("alignRight", QT_TR_NOOP("Align right"), "right", 2);
    c.arrangeMenu->addSeparator();
    arrange("alignTop", QT_TR_NOOP("Align top"), "top", 2);
    arrange("alignVCenter", QT_TR_NOOP("Align vertical centers"), "vcenter", 2);
    arrange("alignBottom", QT_TR_NOOP("Align bottom"), "bottom", 2);
    c.arrangeMenu->addSeparator();
    arrange("distributeHorizontal", QT_TR_NOOP("Distribute horizontal centers"), "distribute_horizontal", 3);
    arrange("distributeVertical", QT_TR_NOOP("Distribute vertical centers"), "distribute_vertical", 3);
    c.arrangeMenu->addSeparator();
    arrange("distributeHorizontalGaps", QT_TR_NOOP("Distribute horizontal gaps"), "distribute_horizontal_gaps", 3);
    arrange("distributeVerticalGaps", QT_TR_NOOP("Distribute vertical gaps"), "distribute_vertical_gaps", 3);
    panel->arrangeButton->setMenu(c.arrangeMenu);
    connect(QApplication::clipboard(), &QClipboard::dataChanged, this, [this] {
        pasteCount = 0;
        updateCommands();
    });
    c.locate = add("locate", QT_TR_NOOP("Locate source"), Qt::Key_F4, [this] {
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
    bindButton(panel->editStyleButton, c.style);
    bindButton(panel->addMeasurement, c.addMeasurement);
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

void Studio::retranslateCommands() {
    for (auto *action : findChildren<QAction *>()) {
        const auto translationToken = action->property("translationSource").toString().toUtf8();
        const auto detail = action->property("translationDetail").toString().toUtf8();
        if (!translationToken.isEmpty())
            action->setText(tr(translationToken.constData()));
        if (!detail.isEmpty())
            action->setStatusTip(tr(detail.constData()));
    }
    auto &c = commands;
    c.constructions->setTitle(tr("Construct"));
    c.marks->setTitle(tr("Marks"));
    c.arrangeMenu->setTitle(tr("Align and distribute"));
    for (auto *menu : {c.constructions, c.marks}) {
        QString detail;
        for (auto *action : menu->actions()) {
            if (action->isChecked()) {
                detail = action->text();
                break;
            }
        }
        menu->menuAction()->setStatusTip(detail);
    }
    c.rename->setText(panel->editName->accessibleName());
    c.rename->setStatusTip(panel->editName->toolTip());
    c.color->setText(panel->custom->accessibleName());
    c.style->setText(panel->editStyleButton->accessibleName());
    c.addMeasurement->setText(panel->addMeasurement->accessibleName());
    c.addMeasurement->setStatusTip(tr("Show length, radius, angle, area or coordinates on the drawing. The label updates as you drag."));
    c.apply->setText(panel->apply->text());
    c.restore->setText(panel->restore->text());
    updateCommands();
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
    for (auto *menu : {c.constructions, c.marks}) {
        enable(menu->menuAction(), drawing);
        for (auto *action : menu->actions())
            enable(action, drawing);
    }
    c.cancel->setEnabled(drawing);
    enable(c.fit, drawing && document.contains("frame"), tr("The drawing is already fitted."));
    enable(c.undo, drawing && canUndo, tr("Nothing to undo."));
    enable(c.redo, drawing && canRedo, tr("Nothing to redo."));
    // Don't let a dialog or layout change interrupt a drag before its release.
    c.open->setEnabled(ready);
    c.recover->setEnabled(ready && autosave != nullptr);
    c.restart->setEnabled(ready);
    c.openLogs->setEnabled(ready || session.state() == Session::State::Offline);
    c.exportLogs->setEnabled(ready || session.state() == Session::State::Offline);
    c.shortcuts->setEnabled(ready);
    c.palette->setEnabled(ready);
    c.examples->setEnabled(drawing);
    for (auto *action : {c.zoomIn, c.zoomOut, c.resetView, c.fitView, c.paperPreview})
        enable(action, drawing);
    const auto selectedNames = panel->selectedNames();
    const auto items = document["objects"].toObject();
    bool locked = false, hasOffset = false;
    for (const auto &name : selectedNames) {
        const auto item = items.value(name).toObject();
        locked |= item["locked"].toBool();
        hasOffset |= item.contains("offset");
    }
    const bool hidden = panel->visibleCheck->checkState() != Qt::Checked;
    const bool labelHidden = panel->pointLabelCheck->checkState() != Qt::Checked;
    const bool allLocked = panel->lockedCheck->checkState() == Qt::Checked;
    const bool single = selectedNames.size() == 1;
    const auto unlock = locked ? tr("Unlock the object to edit it.") : QString();
    auto updateAction = [](QAction *action, const QString &label, Icons::Shape shape) {
        if (action->text() != label || action->icon().isNull()) {
            action->setText(label);
            action->setIcon(Icons::get(shape));
        }
    };
    updateAction(c.visibility, single ? (hidden ? tr("Show object") : tr("Hide object"))
                                      : (hidden ? tr("Show selected objects") : tr("Hide selected objects")),
                 hidden ? Icons::Visible : Icons::Hidden);
    c.pointLabel->setText(single ? (labelHidden ? tr("Show point name") : tr("Hide point name"))
                                : (labelHidden ? tr("Show selected point names") : tr("Hide selected point names")));
    updateAction(c.lock, single ? (allLocked ? tr("Unlock object") : tr("Lock object"))
                                : (allLocked ? tr("Unlock selected objects") : tr("Lock selected objects")),
                 allLocked ? Icons::Unlock : Icons::Lock);
    enable(c.visibility, object && panel->selectedHasRenderable());
    enable(c.pointLabel, object && panel->selectedIsPoint(), tr("Select a point first."));
    enable(c.lock, object);
    enable(c.dependents, object && single);
    enable(c.deleteObject, object && !locked, unlock);
    enable(c.resetLabel, object && !locked && hasOffset,
           locked ? unlock : tr("Drag a label to set its position."));
    enable(c.sidebar, drawing);
    enable(c.exportDrawing, drawing);
    enable(c.print, drawing);
    enable(c.publicationScale, drawing);
    enable(c.mathFont, drawing);
    enable(c.math, drawing);
    enable(c.rename, object && single && !locked, unlock);
    enable(c.copy, object);
    enable(c.paste, drawing && canPasteSelection());
    enable(c.appendDrawing, drawing);
    enable(c.selectAll, drawing && !canvas->visibleObjectIds().isEmpty());
    const auto alignIssue = drawing ? panel->arrangementIssue(2) : QString();
    const auto distributeIssue = selectedNames.size() < 3 && drawing ? panel->arrangementIssue(3) : alignIssue;
    for (auto *action : c.arrangements) {
        const auto &issue = action->property("arrangementMinimum").toInt() == 3 ? distributeIssue : alignIssue;
        enable(action, drawing && issue.isEmpty(), issue);
    }
    c.arrangeMenu->menuAction()->setEnabled(drawing && selectedNames.size() >= 2);
    panel->arrangeButton->setEnabled(drawing && selectedNames.size() >= 2);
    panel->arrangeButton->setToolTip(alignIssue.isEmpty() ? tr("Align and distribute") : alignIssue);
    c.deleteObject->setText(single ? tr("Delete object") : tr("Delete selected objects"));
    enable(c.color, object && !locked && panel->selectedHasRenderable(), unlock);
    enable(c.style, object && !locked && panel->selectedHasRenderable(), unlock);
    enable(c.addMeasurement, object && panel->selectedCanMeasure(), tr("Select an object with a measurement."));
    updateSelectionCommands(drawing);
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
    if (!id || !panel->selectedIds().contains(id))
        panel->select(id);
    auto *menu = new QMenu(this);
    menu->setObjectName("drawingMenu");
    menu->setAttribute(Qt::WA_DeleteOnClose);
    const auto &c = commands;
    if (id) {
        const auto modes=selectionModes();
        for(const auto &mode:modes.mid(0,3))if(c.selected.value(mode)&&c.selected[mode]->isEnabled())menu->addAction(c.selected[mode]);
        if(modes.size()>3){auto *more=menu->addMenu(tr("More selected constructions"));for(const auto &mode:modes.mid(3))if(c.selected.value(mode)&&c.selected[mode]->isEnabled())more->addAction(c.selected[mode]);}
        if(!modes.isEmpty())menu->addSeparator();
        menu->addActions({c.copy, c.paste});
        menu->addSeparator();
        menu->addActions({c.rename, c.color, c.style, c.locate});
        if (panel->selectedIds().size() >= 2)
            menu->addMenu(c.arrangeMenu);
        if (panel->selectedCanMeasure())
            menu->addAction(c.addMeasurement);
        if (canvas->canLabel(id) || c.resetLabel->isEnabled())
            menu->addAction(c.resetLabel);
        menu->addSeparator();
        menu->addAction(c.visibility);
        if (panel->selectedIsPoint())
            menu->addAction(c.pointLabel);
        menu->addAction(c.lock);
        menu->addSeparator();
        menu->addActions({c.dependents, c.deleteObject});
    } else {
        menu->addActions(c.tools);
        menu->addMenu(c.constructions);
        menu->addMenu(c.marks);
        menu->addSeparator();
        menu->addActions({c.paste, c.selectAll, c.resetView, c.fitView, c.fit, c.paperPreview, c.sidebar, c.palette,c.cleanupHelpers});
    }
    menu->addSeparator();
    menu->addActions({c.undo, c.redo});
    menu->popup(globalPosition);
}

void Studio::showShortcuts() {
    auto *dialog = new ShortcutGuide(this, commands.shortcuts->text(),
        tr("Use single-letter shortcuts on the canvas. Scroll to zoom. Drag with Space or the middle button to pan."),
        tr("Close"));
    const auto &c = commands;
    auto native = [](QKeySequence key) { return key.toString(QKeySequence::NativeText); };
    auto alt = native(Qt::ALT | Qt::Key_0);
    alt.chop(1);
    if (alt.endsWith('+')) alt.chop(1);
    QStringList enterKeys{native(Qt::Key_Return), native(Qt::Key_Enter)};
    enterKeys.removeDuplicates();
    dialog->section(0, tr("Document"), {c.newFile, c.open, c.save, c.saveAs, c.exportDrawing, c.print, c.undo, c.redo});
    dialog->section(0, tr("Object and source"), {c.rename, c.locate, c.selectAll, c.copy, c.paste, c.deleteObject, c.apply},
                    {{tr("Clear object search"), native(Qt::Key_Escape)},
                     {tr("Select first search result"), enterKeys.join('\n')}});
    dialog->section(0, tr("Workspace"), {c.sidebar, c.palette, c.examples, c.shortcuts});
    dialog->section(1, tr("Canvas"), c.tools + c.constructions->actions() + c.marks->actions()
                    + QList<QAction *>{c.math, c.cancel},
                    {{tr("Pan (hold and drag)"), native(Qt::Key_Space)},
                     {tr("Cancel active drag"), native(Qt::Key_Escape)}});
    dialog->section(1, tr("View"), {c.zoomIn, c.zoomOut, c.resetView, c.fitView, c.fit, c.paperPreview,
                    findChild<QAction *>("gridVisible"), findChild<QAction *>("snapEnabled")},
                    {{tr("Temporarily bypass snapping"), alt}});
    // Keep this guide honest if a new command receives a shortcut later.
    dialog->remaining(findChildren<QAction *>(QString(), Qt::FindDirectChildrenOnly), tr("Other shortcuts"));
    dialog->present();
}
