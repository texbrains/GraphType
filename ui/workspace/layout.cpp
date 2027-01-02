#include "studio.h"
#include "theme.h"
#include "canvas/canvas.h"
#include "icons/icons.h"
#include "inspector.h"
#include "translations.h"

#include <QActionGroup>
#include <QLabel>
#include <QFile>
#include <QLocale>
#include <QMenu>
#include <QPainter>
#include <QPushButton>
#include <QSettings>
#include <QToolTip>
#include <QSplitter>
#include <QScrollArea>
#include <QResizeEvent>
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
    auto *label = new QLabel;
    label->setAccessibleName(name);
    auto render = [label, file, size, dpr] {
        QPixmap image(size * dpr);
        image.setDevicePixelRatio(dpr);
        image.fill(Qt::transparent);
        QPainter painter(&image);
        QFile asset(file);
        if (asset.open(QIODevice::ReadOnly)) {
            auto bytes = asset.readAll();
            if (file == ":/wordmark.svg") {
                const auto color = Theme::colors().wordmark.name().toLatin1();
                bytes.replace("#1c2029", color);
                bytes.replace("#f3f5fa", color);
            }
            QSvgRenderer(bytes).render(&painter, QRectF({}, size));
        }
        painter.end();
        label->setPixmap(image);
    };
    render();
    if (file == ":/wordmark.svg")
        QObject::connect(&Theme::controller(), &Theme::Controller::changed, label, render);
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
    file->setProperty("uiRole", "ghost");
    auto *menu = new QMenu(file);
    menu->addActions({commands.newFile, commands.open, commands.appendDrawing, commands.examples, commands.recover});
    if (commands.fileAssociation->isVisible())
        menu->addAction(commands.fileAssociation);
    menu->addSeparator();
    menu->addActions({commands.save, commands.saveAs, commands.publicationScale, commands.mathFont, commands.exportDrawing, commands.print});
    menu->addSeparator();
    menu->addActions({commands.palette, commands.shortcuts, commands.restart});
    menu->addSeparator();
    menu->addActions({commands.diagnosticCenter, commands.openLogs, commands.exportLogs});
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
    auto *appearance = iconButton(right, "appearance", tr("Appearance"), Icons::get(Icons::Appearance));
    auto *themes = new QMenu(appearance);
    themes->setObjectName("appearanceMenu");
    auto *themeGroup = new QActionGroup(appearance);
    themeGroup->setExclusive(true);
    auto addTheme = [&](Theme::Mode mode) {
        auto *action = themes->addAction(QString());
        action->setObjectName("theme-" + Theme::key(mode));
        action->setCheckable(true);
        action->setData(Theme::key(mode));
        themeGroup->addAction(action);
        return action;
    };
    auto *light = addTheme(Theme::Mode::Light);
    auto *dark = addTheme(Theme::Mode::Dark);
    auto *system = addTheme(Theme::Mode::System);
    auto translateTheme = [this, appearance, light, dark, system] {
        appearance->setAccessibleName(tr("Appearance"));
        appearance->setToolTip(tr("Appearance"));
        light->setText(tr("Light"));
        dark->setText(tr("Dark"));
        system->setText(tr("Follow system"));
    };
    translateTheme();
    auto syncTheme = [themeGroup] {
        for (auto *action : themeGroup->actions())
            action->setChecked(action->data().toString() == Theme::key(Theme::controller().mode()));
    };
    syncTheme();
    appearance->setMenu(themes);
    connect(&Theme::controller(), &Theme::Controller::changed, appearance, syncTheme);
    connect(themeGroup, &QActionGroup::triggered, this, [this](QAction *action) {
        if (!Theme::controller().setMode(Theme::modeFromKey(action->data().toString())))
            showNotice(tr("Could not save your appearance preference."), true);
    });
    connect(group, &QActionGroup::triggered, this, [this, group, language, file, translateTheme](QAction *action) {
        const auto code = action->data().toString();
        group->setEnabled(false);
        session.enqueue([this, code, language, file, translateTheme](Session::Step step) {
            QJsonObject request{{"op", "language"}, {"language", code}};
            const auto prior = feedback->sourceError();
            if (prior && prior->code == "source.apply" && pending())
                request.insert("draft", source->sourceText());
            step.request(request, [this, step, code, language, file, translateTheme, prior](const QJsonObject &reply) {
                if (!reply["ok"].toBool() || !Translations::switchTo(code)) {
                    step.finish(false);
                    return;
                }
                diagnostics = reply["warnings"].toArray();
                publicationError = reply["publicationError"].toString();
                applyDiagnostics(reply);
                if (prior) {
                    auto updated = *prior;
                    if (prior->code == "source.apply" && reply.contains("draftDiagnostic")) {
                        const auto report = reply["draftDiagnostic"].toObject();
                        updated.message = report["message"].toString();
                        updated.line = report["line"].toInt();
                    } else if (prior->code == "source.unsafe_input") {
                        updated.message = SourceEditor::unsafeInputMessage();
                    }
                    if (updated.message.isEmpty()) {
                        panel->setSourceError({}, 0);
                        feedback->setSourceError(std::nullopt, false);
                    } else {
                        panel->setSourceError(updated.message, updated.line);
                        feedback->setSourceError(updated, false);
                    }
                }
                if (feedback) feedback->retranslate();
                file->setText(tr("File"));
                translateTheme();
                language->setAccessibleName(tr("Language"));
                language->setToolTip(tr("Language"));
                retryEngine->setText(tr("Retry engine"));
                saveSnapshotButton->setText(tr("Save confirmed copy…"));
                if (!recoveryStatus->isHidden()) {
                    const bool error = recoveryStatus->property("tone").toString() == "error";
                    recoveryStatus->setText(error ? tr("Recovery copy error") : tr("Recovery copy saved"));
                    if (!error)
                        recoveryStatus->setToolTip(tr("Use Save to write the drawing to its file."));
                }
                panel->retranslate();
                retranslateCommands();
                updateCompactLayout();
                updateControls();
                step.finish(true);
            });
        }, [this, group, code](bool ok) {
            group->setEnabled(true);
            for (auto *item : group->actions())
                item->setChecked(item->data().toString() == QString::fromUtf8(qgetenv("GRAPHTYPE_LANGUAGE")));
            if (ok) {
                QSettings settings;
                settings.setValue("language", code);
                settings.sync();
                if (settings.status() != QSettings::NoError)
                    showNotice(tr("Could not save your language preference."), true);
            } else {
                showNotice(tr("Could not change the language."), true);
            }
        });
    });
    auto *side = commands.sidebar;
    bindButton(iconButton(right, side->objectName(), side->text(), side->icon()), side);
    separator(right);
    auto *exportButton = new QPushButton(commands.exportDrawing->icon(), commands.exportDrawing->text());
    exportButton->setProperty("uiRole", "primary");
    bindButton(exportButton, commands.exportDrawing);
    connect(commands.exportDrawing, &QAction::changed, exportButton, [this, exportButton] { exportButton->setText(commands.exportDrawing->text()); });
    right->addWidget(exportButton);
    return header;
}

QWidget *Studio::createTools() {
    auto *rail = new QWidget;
    rail->setObjectName("tools");
    toolRail = new QScrollArea;
    toolRail->setObjectName("toolRail");
    toolRail->setWidget(rail);
    toolRail->setWidgetResizable(true);
    toolRail->setFrameShape(QFrame::NoFrame);
    toolRail->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    toolRail->setVerticalScrollBarPolicy(Qt::ScrollBarAsNeeded);
    toolRail->setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Expanding);
    auto *tools = new QVBoxLayout(rail);
    tools->setContentsMargins(7, 14, 8, 10);
    tools->setSpacing(4);
    auto addTool = [&](QAction *command) {
        auto *button = new QToolButton;
        button->setDefaultAction(command);
        button->setAccessibleName(command->text());
        connect(command, &QAction::changed, button, [button, command] {
            button->setAccessibleName(command->text());
            button->setToolTip(command->toolTip().isEmpty() ? command->text() : command->toolTip());
        });
        button->setObjectName(command->objectName());
        button->setToolButtonStyle(Qt::ToolButtonTextUnderIcon);
        button->setIconSize({21, 21});
        button->setSizePolicy(QSizePolicy::MinimumExpanding, QSizePolicy::Preferred);
        button->setMinimumHeight(qMax(49, button->sizeHint().height()));
        button->setMaximumHeight(qMax(53, button->sizeHint().height()));
        tools->addWidget(button, 1);
        railButtons.append(button);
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
        group->setToolTip(group->text());
        auto *button = addTool(group);
        button->setPopupMode(QToolButton::InstantPopup);
        for (auto *action : menu->actions()) {
            connect(action, &QAction::toggled, group, [group, action, icon](bool checked) {
                group->setChecked(checked);
                group->setIcon(checked ? action->icon() : icon);
                group->setStatusTip(checked ? action->text() : QString());
                group->setToolTip(checked ? action->toolTip() : group->text());
            });
        }
    }
    addTool(commands.math);
    tools->addStretch(1);
    toolRail->setFixedWidth(qMax(72, rail->sizeHint().width() + 2));
    return toolRail;
}

void Studio::resizeEvent(QResizeEvent *event) {
    QWidget::resizeEvent(event);
    updateCompactLayout();
}

void Studio::updateCompactLayout() {
    if (!toolRail || !snapControl || !paperControl || !fitControl) return;
    const bool shortWindow = height() < 700;
    if (shortWindow != compactRail) {
        compactRail = shortWindow;
        auto *layout = toolRail->widget()->layout();
        layout->setContentsMargins(compactRail ? 4 : 7, compactRail ? 8 : 14,
                                   compactRail ? 4 : 8, compactRail ? 8 : 10);
        for (auto *button : railButtons) {
            button->setToolButtonStyle(compactRail ? Qt::ToolButtonIconOnly : Qt::ToolButtonTextUnderIcon);
            button->setIconSize(compactRail ? QSize(20, 20) : QSize(21, 21));
            button->setAccessibleName(button->defaultAction() ? button->defaultAction()->text() : button->text());
        }
    }
    for (auto *button : railButtons) {
        const int hint = button->sizeHint().height();
        button->setMaximumHeight(qMax(compactRail ? 36 : 53, hint));
        button->setMinimumHeight(qMax(compactRail ? 32 : 49, hint));
    }
    const int railWidth = compactRail ? 64 : qMax(72, toolRail->widget()->sizeHint().width() + 2);
    if (toolRail->width() != railWidth) toolRail->setFixedWidth(railWidth);
    const bool narrow = width() < 1050;
    if (narrow != compactFooter) {
        compactFooter = narrow;
        snapControl->setToolButtonStyle(narrow ? Qt::ToolButtonIconOnly : Qt::ToolButtonTextOnly);
        paperControl->setToolButtonStyle(narrow ? Qt::ToolButtonIconOnly : Qt::ToolButtonTextOnly);
        fitControl->setText(narrow ? QString() : commands.fitView->text());
        fitControl->setAccessibleName(commands.fitView->text());
        notice->setWordWrap(narrow);
        notice->setMaximumHeight(narrow ? notice->fontMetrics().lineSpacing() * 2 + 2 : QWIDGETSIZE_MAX);
    }
}


Studio::Studio(std::unique_ptr<Engine> engine) : session(std::move(engine)) {
    setObjectName("studio");
    setAcceptDrops(true);
    resize(1200, 800);
    auto *layout = new QVBoxLayout(this);
    layout->setContentsMargins(0, 0, 0, 0);
    layout->setSpacing(0);
    canvas = new Canvas(this);
    canvas->setAcceptDrops(true);
    canvas->installEventFilter(this);
    panel = new Inspector(this);
    source = panel->source;
    source->installEventFilter(this);
    source->viewport()->installEventFilter(this);
    createCommands();
    layout->addWidget(createHeader());

    auto *body = new QHBoxLayout;
    body->setSpacing(0);
    body->addWidget(createTools());
    auto *split = new QSplitter;
    split->setHandleWidth(7);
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
    notice->setWordWrap(false);
    notice->setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Preferred);
    status->addWidget(notice, 1);
    recoveryStatus = new QLabel;
    recoveryStatus->setObjectName("recoveryStatus");
    recoveryStatus->hide();
    status->addWidget(recoveryStatus);
    retryEngine = new QPushButton(tr("Retry engine"));
    retryEngine->setObjectName("retryEngine");
    retryEngine->hide();
    connect(retryEngine, &QPushButton::clicked, &session, &Session::restart);
    status->addWidget(retryEngine);
    saveSnapshotButton = new QPushButton(tr("Save confirmed copy…"));
    saveSnapshotButton->setObjectName("saveSnapshot");
    saveSnapshotButton->hide();
    connect(saveSnapshotButton, &QPushButton::clicked, this, &Studio::saveSnapshot);
    status->addWidget(saveSnapshotButton);
    summary = new QLabel;
    summary->setObjectName("summary");
    status->addWidget(summary);
    auto *diagnosticButton = new QPushButton;
    diagnosticButton->setObjectName("diagnosticsButton");
    diagnosticButton->setProperty("uiRole", "ghost");
    status->addWidget(diagnosticButton);
    feedback = new Feedback(this, canvas, diagnosticButton, commands.openLogs, commands.exportLogs);
    feedback->setSessionId(session.diagnosticSessionId());
    feedback->setObjectNameResolver([this](qint64 id) { return panel->nameOf(id); });
    feedback->setRetry([this](const QString &code) {
        if (code == "engine.disconnected") { session.restart(); return; }
        if (code == "native.snapshot") { saveSnapshot(); return; }
        auto *command = code == "native.save_as" ? commands.saveAs :
                        code == "native.save" ? commands.save :
                        code == "native.append" ? commands.appendDrawing :
                        code == "publication.print" ? commands.print : commands.exportDrawing;
        if (command->isEnabled()) command->trigger();
    });
    feedback->setLocate([this](qint64 id, int line, bool sourceLine) {
        if (!idle() || session.state() != Session::State::Online)
            return false;
        panel->show();
        if (sourceLine && line > 0 && pending() && id == 0) {
            panel->locateDiagnosticLine(line);
            return true;
        }
        if (pending()) return false;
        if (id > 0 && !panel->nameOf(id).isEmpty())
            panel->select(id);
        else if (!sourceLine || line <= 0)
            return false;
        if (sourceLine) {
            if (line > 0) panel->locateDiagnosticLine(line);
            else panel->locateSource();
        }
        return true;
    });
    separator(status);
    auto *zoom = new QPushButton("100%");
    zoom->setProperty("uiRole", "ghost");
    zoom->setAccessibleName(commands.resetView->text());
    bindButton(zoom, commands.resetView);
    connect(commands.resetView, &QAction::changed, zoom, [this, zoom] { zoom->setAccessibleName(commands.resetView->text()); });
    connect(canvas, &Canvas::zoomChanged, zoom, [zoom](double factor) {
        zoom->setText(QString::number(factor * 100, 'f', factor < 0.1 ? 1 : 0) + "%");
    });
    status->addWidget(zoom);
    snapControl = qobject_cast<QToolButton *>(createSnapControl());
    status->addWidget(snapControl);
    auto *preview = new QToolButton;
    preview->setObjectName("paperControl");
    paperControl = preview;
    preview->setDefaultAction(commands.paperPreview);
    preview->setToolButtonStyle(Qt::ToolButtonTextOnly);
    status->addWidget(preview);
    auto *fit = new QPushButton(commands.fitView->icon(), commands.fitView->text());
    fitControl = fit;
    fit->setObjectName("fitControl");
    fit->setProperty("uiRole", "ghost");
    bindButton(fit, commands.fitView);
    connect(commands.fitView, &QAction::changed, fit, [this, fit] { fit->setText(compactFooter ? QString() : commands.fitView->text()); });
    status->addWidget(fit);
    layout->addWidget(footer);

    canvas->setMotionResolver([this](const QList<qint64> &ids) { return panel->motionAffected(ids); });
    canvas->setTranslationValidator([this](const QList<qint64> &ids) {
        const auto issue = panel->translationIssue(ids);
        if (!issue.isEmpty()) showNotice(issue, true);
        return issue.isEmpty();
    });
    connect(canvas, &Canvas::toolChanged, this, &Studio::updateControls);
    connect(canvas, &Canvas::drawingCreated, this, &Studio::addDrawing);
    connect(canvas,&Canvas::drawingPreviewCancelled,&session,&Session::cancelDrawingPreview);
    connect(canvas,&Canvas::drawingPreviewRequested,this,[this](quint64 token,const QJsonObject &edit){
        if (!idle() || pending())return;
        const auto revision=session.revision();
        session.drawingPreview({{"op","drawPreview"},{"edit",edit},{"revision",revision}},
            [this,token,revision](const QJsonObject &reply){
                if(revision==session.revision()&&!pending())canvas->drawingPreviewResult(token,reply);
            });
    });
    connect(canvas, &Canvas::dragCancelled, &session, &Session::cancelDrag);
    connect(canvas, &Canvas::moved, this, [this](const QString &name, double x, double y, bool preview) {
        session.drag({{"op", "move"}, {"name", name}, {"x", x}, {"y", y}}, preview);
    });
    connect(canvas, &Canvas::labelMoved, this, [this](const QString &name, double dx, double dy, bool preview) {
        session.drag({{"op", "label"}, {"name", name}, {"offset", QJsonArray{dx, dy}}}, preview);
    });
    connect(canvas, &Canvas::annotationRequested, this, &Studio::addAnnotation);
    connect(canvas, &Canvas::selected, panel, &Inspector::select);
    connect(canvas, &Canvas::selectionSetRequested, panel, &Inspector::selectMany);
    connect(panel, &Inspector::selectionSetChanged, canvas, &Canvas::setSelectionSet);
    connect(canvas, &Canvas::groupMoved, this, [this](const QList<qint64> &ids, double dx, double dy, bool preview) {
        QStringList names;
        for (auto id : ids) {
            const auto name = panel->nameOf(id);
            if (name.isEmpty()) return;
            names.append(name);
        }
        session.drag({{"op", "translate"}, {"names", QJsonArray::fromStringList(names)},
                      {"delta", QJsonArray{dx, dy}}}, preview);
    });
    connect(canvas, &Canvas::batchLabelsMoved, this, [this](const QJsonArray &edits, bool preview) {
        session.drag({{"op", "batch"}, {"edits", edits}}, preview);
    });
    connect(panel, &Inspector::sliderMoved, this, [this](const QJsonObject &cmd, bool preview) {
        session.drag(cmd, preview);
    });
    connect(panel, &Inspector::sliderCancelled, &session, &Session::cancelDrag);
    connect(panel, &Inspector::expressionEditRequested, this, [this](const QJsonObject &cmd, Completion done) {
        // Keep rejected modal edits in history, not in the current banner.
        // Also clear a previous operation failure on a successful retry.
        session.submit(cmd, [this, code = "engine." + cmd["op"].toString(), done = std::move(done)](bool ok) {
            if (ok && feedback) feedback->resolve(code);
            if (done) done(ok);
        });
    });
    connect(panel, &Inspector::curvePreviewRequested, this, &Studio::previewCurve);
    connect(panel, &Inspector::editRequested, this, [this](const QJsonObject &cmd) { session.submit(cmd); });
    connect(canvas, &Canvas::hoverChanged, this, [this](qint64 id) {
        if (QToolTip::isVisible())
            QToolTip::hideText();
        canvas->setToolTip(panel->objectTip(id));
    });
    connect(panel, &Inspector::hoverRequested, canvas, &Canvas::setHover);
    connect(canvas, &Canvas::contextRequested, this, &Studio::showContextMenu);
    connect(panel, &Inspector::contextRequested, this, &Studio::showContextMenu);
    connect(panel, &Inspector::selectionSetChanged, this, &Studio::updateCommands);
    connect(source, &QPlainTextEdit::textChanged, this, [this] {
        panel->setSourceError({}, 0);
        if (feedback) feedback->setSourceError(std::nullopt);
        updateControls();
    });
    connect(source, &SourceEditor::unsafeInput, this, [this] {
        const auto message = SourceEditor::unsafeInputMessage();
        const int line = source->textCursor().blockNumber() + 1;
        showStatus(message, true);
        panel->setSourceError(message, line);
        if (feedback) feedback->setSourceError(Feedback::Entry{
            Feedback::Level::Error, "source.unsafe_input", message, 0, line,
            session.revision(), session.requestId()});
        session.logOperation("source.unsafe_input", "warning");
    });

    session.setPresenter([this](const QJsonObject &frame) { return canvas->display(frame); });
    connect(&session, &Session::scheduleChanged, this, &Studio::updateSchedule);
    connect(&session, &Session::committed, this, &Studio::updateDocument);
    connect(&session, &Session::requestRejected, this, &Studio::reportRejection);
    connect(&session, &Session::interrupted, this, [this](const QString &reason) {
        canvas->cancelDrag();
        panel->cancelSliderDrag();
        panel->pauseInput(true);
        if (session.state() == Session::State::Offline) {
            const auto message = tr("Engine offline. %1").arg(reason);
            showStatus(message, true);
            if (feedback) feedback->setEngineError(Feedback::Entry{
                Feedback::Level::Error, "engine.disconnected", message, 0, 0,
                session.revision(), session.requestId()});
        }
    });
    connect(&session, &Session::previewed, this, [this](const QJsonObject &command) {
        if (command["op"] == "setSlider") {
            const auto value = command["value"].toDouble();
            showNotice(QString("%1 = %2").arg(command["name"].toString(), QString::number(value, 'g', 17)));
            emit previewApplied(value, 0.);
            return;
        }
        if (command["op"] == "translate") {
            const auto delta = command["delta"].toArray();
            const auto x = delta.at(0).toDouble(), y = delta.at(1).toDouble();
            showNotice(tr("Move %1 selected objects").arg(command["names"].toArray().size())
                       + QString("  (%1, %2)").arg(x, 0, 'f', 3).arg(y, 0, 'f', 3));
            emit previewApplied(x, y);
            return;
        }
        if (command["op"] == "batch") {
            showNotice(tr("Move %1 selected labels").arg(command["edits"].toArray().size()));
            emit previewApplied(0, 0);
            return;
        }
        const auto offset = command["offset"].toArray();
        const auto x = offset.isEmpty() ? command["x"].toDouble() : offset.at(0).toDouble();
        const auto y = offset.isEmpty() ? command["y"].toDouble() : offset.at(1).toDouble();
        showNotice(QString("%1   (%2, %3)").arg(command["name"].toString())
                       .arg(x, 0, 'f', 3).arg(y, 0, 'f', 3));
        emit previewApplied(x, y);
    });

    setWindowTitle("GraphType");
    session.submit({{"op", "inspect"}});
}
