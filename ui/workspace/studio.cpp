#include "studio.h"
#include "theme.h"
#include "canvas/canvas.h"
#include "inspector.h"

#include <QApplication>
#include <QFileInfo>
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSignalBlocker>
#include <QTimer>
#include <utility>

bool Studio::pending() const {
    return source->sourceText() != SourceEditor::editorText(document["source"].toString());
}

void Studio::updateSchedule() {
    const bool offline = session.state() == Session::State::Offline;
    const bool online = session.state() == Session::State::Online;
    if (session.state() == Session::State::Restoring)
        showStatus(tr("Restarting the drawing engine…"));
    if (online && feedback)
        feedback->setEngineError(std::nullopt);
    retryEngine->setVisible(offline);
    saveSnapshotButton->setVisible(offline && !document.isEmpty());
    canvas->setAttribute(Qt::WA_TransparentForMouseEvents, session.blockGestures() || panel->isSliderDragging());
    canvas->setEnabled(online && !panel->hasDraft());
    if (source->isReadOnly() != session.busy()) {
        panel->setBusy(session.busy());
        updateCommands();
    }
    for (auto *action : {commands.save, commands.saveAs, commands.newFile})
        action->setEnabled(online);
}

void Studio::apply() {
    if (pending())
        session.submit({{"op", "apply"}, {"source", source->sourceText()}}, [this](bool ok) {
            if (ok) showSuccess(tr("Source changes applied."), "source.apply");
        });
}

void Studio::updateDocument(const QJsonObject &reply, Session::Change change) {
    const bool restored = change == Session::Change::Restore;
    const bool starting = saved.isEmpty();
    const bool newDocument = change == Session::Change::Replace;
    canUndo = reply["canUndo"].toBool();
    canRedo = reply["canRedo"].toBool();
    diagnostics = reply["warnings"].toArray();
    publicationError = reply["publicationError"].toString();
    const bool reset = reply["reset"].toBool();
    const bool updateText = !restored && (reply.contains("textEdit") || (reset && (newDocument || pending())));
    if (updateText) {
        const QSignalBlocker block(source);
        source->syncFromEngine(document["source"].toString(), reset);
    }
    if (updateText)
        source->document()->clearUndoRedoStacks();
    panel->updateScene(reply, newDocument);
    applyDiagnostics(reply, newDocument);
    if (!pending()) {
        panel->setSourceError({}, 0);
        if (feedback) feedback->setSourceError(std::nullopt);
    }
    if (starting || newDocument) {
        path.clear();
        diskStamp.reset();
        recoveredFrom.reset();
        saved = document;
        canvas->setFocus();
    }
    if (newDocument) {
        canvas->resetDocumentView();
        commands.select->setChecked(true);
        canvas->setTool(Canvas::Tool::Select);
        canvas->setFocus();
    }
    updateControls();
    if (restored)
        panel->pauseInput(false);
    if (restored && !starting) {
        const auto message = tr("Engine restarted. The last confirmed drawing was restored. Unconfirmed actions were cancelled and drawing undo history was cleared.");
        showStatus(message, true);
        if (feedback) feedback->post({Feedback::Level::Warning, "engine.restored", message, 0, 0,
                                      session.revision(), session.requestId()}, true);
    }
}

void Studio::showStatus(const QString &message, bool problem) {
    Theme::setTone(notice, problem ? "error" : "muted");
    notice->setText(message);
    notice->setToolTip(message);
}

void Studio::showNotice(const QString &message, bool problem, const QString &code) {
    const bool guide = problem && commands.select && !commands.select->isChecked() && !pending()
        && session.state() == Session::State::Online;
    showStatus(guide ? canvas->instruction() : message, problem && !guide);
    if (feedback && problem) {
        if (code.isEmpty()) session.logUiFailure();
        feedback->post({Feedback::Level::Error, code.isEmpty() ? QStringLiteral("ui.operation_failed") : code,
                        message, 0, 0, session.revision(), session.requestId()}, true);
    }
}

void Studio::showSuccess(const QString &message, const QString &code, const QString &file) {
    showStatus(session.state() == Session::State::Online && !pending() ? canvas->instruction() : message);
    if (feedback)
        feedback->post({Feedback::Level::Success, code, message, 0, 0,
                        session.revision(), session.requestId()}, false, file);
}

void Studio::showDiagnostics() {
    if (feedback) feedback->showCenter();
}

void Studio::applyDiagnostics(const QJsonObject &reply, bool replaced) {
    const auto rows = reply["diagnosticDetails"].toArray();
    panel->setDiagnostics(rows, reply["undefinedObjects"].toArray());
    if (feedback)
        feedback->setDrawing(rows, diagnostics, publicationError, session.revision(), replaced);
}

void Studio::reportRejection(const QString &op, const QString &message, int line, bool preview,
                             quint64 request, qint64 revision) {
    showStatus(message, true);
    if (!feedback || preview)
        return;
    const auto *modal = QApplication::activeModalWidget();
    const bool printDialog = op == "export" && modal && modal->objectName() == "printPreviewDialog";
    Feedback::Entry entry{Feedback::Level::Error, op == "apply" ? "source.apply" :
                          printDialog ? "publication.print" : op == "export" ? "publication.export" : "engine." + op,
                          message, 0, line, revision, request};
    if (op == "apply") {
        panel->setSourceError(message, line);
        feedback->setSourceError(entry);
        return;
    }
    // Inspector edit dialogs show their own errors; no duplicate overlay
    // behind a modal entry form. Actual accepted failures remain in history.
    if (op == "export" && !publicationError.isEmpty()) {
        showPublicationBlock();
        return;
    }
    const bool inlineDialog = op == "draw" || printDialog || op == "setCurve" || op == "setPlaneCurve" || op == "setPath" || op=="setRegion" || op == "setCurveOperation" || op == "setFunction" ||
                              op == "setScalar" || op == "setExpressionPoint";
    feedback->post(entry, !inlineDialog);
}

void Studio::updateControls() {
    bool draft = pending();
    auto filename = path.isEmpty() ? tr("Untitled") : QFileInfo(path).fileName();
    if (recoveredFrom)
        filename = tr("Recovered · %1").arg(recoveredFrom->isEmpty() ? filename : QFileInfo(*recoveredFrom).fileName());
    setWindowTitle(filename + "[*]   —   GraphType");
    setWindowModified(recoveredFrom.has_value() || draft || document != saved);
    if (autosave && !document.isEmpty()) {
        if (isWindowModified())
            autosave->update(document, draft ? source->sourceText() : document["source"].toString(),
                             recoveredFrom.value_or(path));
        else {
            recoveryStatus->hide();
            if (feedback) feedback->resolve("autosave.failed");
            autosave->clear();
        }
    }
    title->setToolTip(filename);
    title->setText(title->fontMetrics().elidedText(filename, Qt::ElideMiddle, 210)
                   + (isWindowModified() ? "  •" : ""));

    canvas->setEnabled(!draft && session.state() == Session::State::Online);
    panel->setDraft(draft);
    if (draft)
        panel->show();
    updateCommands();
    const auto count = int(document["objects"].toObject().size());
    summary->setText(count == 1 ? tr("1 object") : tr("%n objects", nullptr, count));
    if (draft) {
        const auto error = feedback ? feedback->sourceError() : std::nullopt;
        showStatus(error ? error->message : tr("Apply your source changes to update the canvas."), true);
        return;
    }
    if (session.state() == Session::State::Restoring)
        showStatus(tr("Restarting the drawing engine…"));
    else if (session.state() == Session::State::Online)
        showStatus(canvas->instruction());
}

void Studio::addAnnotation(const QJsonObject &node,bool formula) {
    annotationInput(node,formula,{},{});
}

void Studio::annotationInput(const QJsonObject &node,bool formula,const QString &initial,const QString &reason) {
    if (!idle() || pending()) return;
    const auto anchor=panel->nameOf(node["id"].toInteger());
    if(node.contains("id")&&anchor.isEmpty())return;
    const auto revision=session.revision();
    auto *dialog=new QInputDialog(this);
    dialog->setObjectName(formula?"formulaInput":"textInput");
    dialog->setWindowTitle(anchor.isEmpty()?(formula?tr("Place formula"):tr("Place text")):
        (formula?tr("Formula on %1"):tr("Text on %1")).arg(anchor));
    dialog->setOption(QInputDialog::UsePlainTextEditForTextInput,!formula);
    const auto prompt=formula?tr("LaTeX, for example \\vec{F}"):tr("Start a new line with Enter. Put math between $ signs.");
    dialog->setLabelText(reason.isEmpty()?prompt:prompt+"\n"+reason);
    dialog->setTextValue(initial);
    dialog->setOkButtonText(tr("Insert"));
    dialog->setCancelButtonText(tr("Cancel"));
    dialog->resize(formula?360:440,dialog->sizeHint().height());
    connect(dialog,&QInputDialog::textValueSelected,this,[this,node,formula,revision](const QString &input){
        if(input.trimmed().isEmpty())return;
        if(revision!=session.revision()||pending()){
            showNotice(tr("The drawing changed. Please try again."),true);return;
        }
        submitDrawing({{"op","draw"},{"mode",formula?"formula":"text"},{"points",QJsonArray{node}},{"content",input}},
            [this,node,formula,input,revision](bool ok,const QString &reason){
                if(!ok && revision==session.revision() && !pending() && session.state()==Session::State::Online)
                    QTimer::singleShot(0,this,[this,node,formula,input,reason,revision] {
                        if(revision==session.revision()&&idle()&&!pending()) annotationInput(node,formula,input,reason);
                    });
            });
    });
    connect(dialog,&QDialog::rejected,this,[this]{canvas->drawingResult(true);});
    panel->openInput(dialog);
}

void Studio::addObject(const QString &prefix, const QString &expression) {
    const auto existing = document["objects"].toObject();
    auto next = [&](int i) -> QString {
        if (prefix.isEmpty() && i < 26)
            return QChar('A' + i);
        const auto base = prefix.isEmpty() ? QString("P") : prefix;
        return i == 0 ? base : base + QString::number(i);
    };
    int i = 0;
    while (existing.contains(next(i)))
        ++i;
    const auto name = next(i);
    const auto declaration = name + " = " + expression;
    session.submit({{"op", "append"}, {"source", declaration}}, [this, name, declaration](bool ok) {
        if (ok) {
            panel->select(document["objects"].toObject().value(name).toObject().value("id").toInteger());
        } else {
            // Keep a rejected expression available for correction.
            const auto error = notice->text();
            source->appendPlainText(declaration);
            source->setFocus();
            showNotice(error, true);
        }
    });
}

void Studio::addDrawing(const QString &mode,const QJsonArray &points,const QJsonArray &arities,int branch) {
    QJsonObject command{{"op","draw"},{"mode",mode},{"points",points},{"arities",arities}};
    if(branch)command["branch"]=branch;
    submitDrawing(command);
}

void Studio::submitDrawing(QJsonObject command,std::function<void(bool,const QString&)> result) {
    auto done=std::make_shared<std::function<void(bool,const QString&)>>(std::move(result));
    auto complete=[done](bool ok,const QString &reason) {
        if(*done)std::exchange(*done,{})(ok,reason);
    };
    if (!idle() || pending()) {
        const auto reason=tr("The drawing changed. Please try again.");
        canvas->drawingResult(false,reason);complete(false,reason);
        return;
    }
    const auto revision=session.revision();
    session.enqueue([this,revision,command,complete](Session::Step step) {
        if (revision!=session.revision() || pending()) {
            const auto reason=tr("The drawing changed. Please try again.");
            canvas->drawingResult(false,reason);complete(false,reason);
            step.finish(false);return;
        }
        step.request(command,[this,step,complete](const QJsonObject &reply) {
            const bool ok=reply["ok"].toBool();
            if (ok) {
                const auto id=reply["createdId"].toInteger();
                if (id>0) panel->select(id);
            }
            canvas->drawingResult(ok,reply["error"].toString());
            complete(ok,reply["error"].toString());
            step.finish(ok);
        });
    }, [this,complete](bool ok) {
        if(!ok) {
            const auto reason=tr("The drawing operation was not completed.");
            canvas->drawingResult(false,reason);complete(false,reason);
        }
    });
}

// QPlainTextEdit accepts these keys before Qt dispatches window shortcuts.
bool Studio::eventFilter(QObject *watched, QEvent *event) {
    // Native file drops take precedence over the text editor's usual URI
    // insertion; ordinary text drags and its keyboard shortcuts are unchanged.
    if ((watched == canvas || watched == source || watched == source->viewport()) && handleFileDrag(event))
        return true;
    if (watched == source && (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress)) {
        const auto *key = static_cast<QKeyEvent *>(event);
        // A text undo can exactly restore the applied source. Keep its redo local
        // until another edit is committed, even though the draft flag has cleared.
        if (key->matches(QKeySequence::Redo) && source->document()->isRedoAvailable()) {
            if (event->type() == QEvent::ShortcutOverride) {
                event->accept();
                return true;
            }
            return false;
        }
        if (event->type() != QEvent::KeyPress)
            return false;
        if (commands.apply->shortcuts().contains(QKeySequence(key->keyCombination()))) {
            commands.apply->trigger();
            return true;
        }
        if (!panel->hasDraft() && (key->matches(QKeySequence::Undo) || key->matches(QKeySequence::Redo))) {
            (key->matches(QKeySequence::Undo) ? commands.undo : commands.redo)->trigger();
            return true;
        }
    }
    return QWidget::eventFilter(watched, event);
}
