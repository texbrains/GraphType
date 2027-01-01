#include "studio.h"
#include "canvas/canvas.h"
#include "inspector.h"

#include <QFileInfo>
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSignalBlocker>

bool Studio::pending() const {
    return source->toPlainText() != document["source"].toString();
}

void Studio::updateSchedule() {
    const bool offline = session.state() == Session::State::Offline;
    const bool online = session.state() == Session::State::Online;
    if (session.state() == Session::State::Restoring)
        showNotice(tr("Restarting the drawing engine…"));
    retryEngine->setVisible(offline);
    saveSnapshotButton->setVisible(offline && !document.isEmpty());
    canvas->setAttribute(Qt::WA_TransparentForMouseEvents, session.blockGestures());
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
        session.submit({{"op", "apply"}, {"source", source->toPlainText()}});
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
    if (updateText && pending()) {
        const QSignalBlocker block(source);
        if (reset) {
            source->setPlainText(document["source"].toString());
        } else {
            auto cursor = source->textCursor();
            const auto patch = reply["textEdit"].toArray();
            cursor.setPosition(patch[0].toInt());
            cursor.setPosition(patch[0].toInt() + patch[1].toInt(), QTextCursor::KeepAnchor);
            cursor.insertText(patch[2].toString());
        }
    }
    if (updateText)
        source->document()->clearUndoRedoStacks();
    panel->updateScene(reply, newDocument);
    if (starting || newDocument) {
        path.clear();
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
    if (restored && !starting)
        showNotice(tr("Engine restarted. The last confirmed drawing was restored. Unconfirmed actions were cancelled and drawing undo history was cleared."), true);
}

void Studio::showNotice(const QString &message, bool problem) {
    const auto style = problem ? "color: #a3381d" : "color: #585f70";
    if (notice->styleSheet() != style)
        notice->setStyleSheet(style);
    notice->setText(message);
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
            autosave->update(document, source->toPlainText(), recoveredFrom.value_or(path));
        else {
            recoveryStatus->hide();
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
        showNotice(tr("Apply your source changes to update the canvas."), true);
        return;
    }
    QStringList warnings;
    for (auto warning : diagnostics)
        warnings << warning.toString();
    if (!warnings.isEmpty())
        showNotice(warnings.join("  ·  "), true);
    else
        showNotice(canvas->instruction());
}

void Studio::addAnnotation(qint64 id, bool formula) {
    const QString anchor = panel->nameOf(id);
    if (anchor.isEmpty() || !idle() || pending())
        return;
    auto *dialog = new QInputDialog(this);
    dialog->setObjectName(formula ? "formulaInput" : "textInput");
    dialog->setWindowTitle((formula ? tr("Formula on %1") : tr("Text on %1")).arg(anchor));
    dialog->setOption(QInputDialog::UsePlainTextEditForTextInput, !formula);
    dialog->setLabelText(formula ? tr("LaTeX, for example \\vec{F}")
                                 : tr("Start a new line with Enter. Put math between $ signs."));
    dialog->setOkButtonText(tr("Insert"));
    dialog->setCancelButtonText(tr("Cancel"));
    dialog->resize(formula ? 360 : 440, dialog->sizeHint().height());
    connect(dialog, &QInputDialog::textValueSelected, this, [this, anchor, formula](const QString &input) {
        if (input.trimmed().isEmpty())
            return;
        const auto quoted = QJsonDocument(QJsonArray{input}).toJson(QJsonDocument::Compact);
        const auto argument = QString::fromUtf8(quoted.sliced(1, quoted.size() - 2));
        addObject("note", (formula ? "formula(" : "text(") + anchor + ", " + argument + ")");
    });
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
