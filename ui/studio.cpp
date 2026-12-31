#include "studio.h"
#include "canvas/canvas.h"
#include "inspector.h"

#include <QFileInfo>
#include <QInputDialog>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QPlainTextEdit>
#include <QSignalBlocker>

bool Studio::pending() const {
    return source->toPlainText() != document["source"].toString();
}

bool Studio::idle() const {
    return !active && moves.empty() && jobs.empty();
}

void Studio::apply() {
    if (pending())
        submit({{"op", "apply"}, {"source", source->toPlainText()}});
}

void Studio::enqueue(Operation start, Completion done) {
    jobs.push_back({std::move(start), std::move(done)});
    dispatch();
}

void Studio::queueDrag(QJsonObject command, bool preview) {
    // Coalesce only the unsubmitted preview. Each release ends a gesture
    // and must survive further input until the engine has committed it.
    if (!moves.empty() && moves.back().value("preview").toBool())
        moves.pop_back();
    dragging = preview;
    command["preview"] = preview;
    moves.push_back(std::move(command));
    dispatch();
}

void Studio::dispatch() {
    // While a document operation is queued, let the current gesture finish
    // but don't start another gesture against a soon-to-be replaced view.
    if (!dragging && !jobs.empty())
        canvas->setAttribute(Qt::WA_TransparentForMouseEvents);
    if (active || (dragging && moves.empty()))
        return;
    if (idle()) {
        panel->setBusy(false);
        updateCommands();
        canvas->setAttribute(Qt::WA_TransparentForMouseEvents, false);
        return;
    }

    active = true;
    if (!source->isReadOnly()) {
        panel->setBusy(true);
        updateCommands();
    }
    auto finish = [this] {
        active = false;
        dispatch();
    };
    if (!moves.empty()) {
        auto command = std::move(moves.front());
        moves.pop_front();
        edit(command, [finish](bool) { finish(); });
        return;
    }
    auto job = std::move(jobs.front());
    jobs.pop_front();
    job.start([finish, done = std::move(job.done)](bool ok) {
        if (done)
            done(ok);
        finish();
    });
}

void Studio::submit(const QJsonObject &command, Completion done) {
    enqueue([this, command](Completion finish) { edit(command, finish); }, std::move(done));
}

void Studio::edit(const QJsonObject &command, Completion done) {
    session.request(command, [this, command, done = std::move(done)](const QJsonObject &reply) {
        const bool preview = command["preview"].toBool();
        const bool ok = reply["ok"].toBool();
        if (!ok || !canvas->display(reply)) {
            const auto error = ok ? tr("Could not display the drawing.") : reply["error"].toString();
            // A rejected release must restore the accepted scene. A missing
            // base also invalidates the document patch, so recover both together.
            if ((ok && !reply["reset"].toBool()) || (!ok && !preview && command.contains("preview"))) {
                edit({{"op", "inspect"}}, [this, done, ok, error](bool recovered) {
                    if (recovered && !ok)
                        showNotice(error, true);
                    done(ok && recovered);
                });
            } else {
                showNotice(error, true);
                done(false);
            }
            return;
        }

        if (preview) {
            const auto offset = command["offset"].toArray();
            const auto x = offset.isEmpty() ? command["x"].toDouble() : offset.at(0).toDouble();
            const auto y = offset.isEmpty() ? command["y"].toDouble() : offset.at(1).toDouble();
            showNotice(QString("%1   (%2, %3)").arg(command["name"].toString())
                           .arg(x, 0, 'f', 3).arg(y, 0, 'f', 3));
            emit previewApplied(x, y);
        } else {
            updateDocument(reply, command["op"] == "open" || command["op"] == "new");
            updateControls();
        }
        // QWidget::update schedules painting. Start the next request now,
        // before the event loop paints the frame we just accepted.
        done(true);
    });
}

void Studio::updateDocument(const QJsonObject &reply, bool newDocument) {
    canUndo = reply["canUndo"].toBool();
    canRedo = reply["canRedo"].toBool();
    diagnostics = reply["warnings"].toArray();
    const bool reset = reply["reset"].toBool();
    if (reset) {
        document = reply["document"].toObject();
    } else {
        if (reply.contains("textEdit")) {
            const auto patch = reply["textEdit"].toArray();
            auto text = document["source"].toString();
            text.replace(patch[0].toInteger(), patch[1].toInteger(), patch[2].toString());
            document["source"] = text;
        }
        if (reply["frame"].isNull())
            document.remove("frame");
        else if (reply.contains("frame"))
            document["frame"] = reply["frame"];
        if (reply.contains("objects")) {
            QJsonObject items;
            for (const auto row : reply["objects"].toArray()) {
                const auto item = row.toObject();
                QJsonObject object{{"id", item["id"]}, {"color", item["color"]}};
                for (const auto *key : {"offset", "hidden", "labelHidden", "locked",
                                        "width", "dash", "fill", "opacity", "arrow", "fontSize"}) {
                    if (item.contains(key))
                        object[key] = item[key];
                }
                items.insert(item["name"].toString(), object);
            }
            document["objects"] = items;
        } else if (reply.contains("itemUpdates")) {
            auto items = document["objects"].toObject();
            const auto updates = reply["itemUpdates"].toObject();
            for (auto it = updates.begin(); it != updates.end(); ++it)
                items.insert(it.key(), it.value());
            document["objects"] = items;
        }
    }
    if ((reset || reply.contains("textEdit")) && pending()) {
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
    if (reset || reply.contains("textEdit"))
        source->document()->clearUndoRedoStacks();
    panel->updateScene(reply, newDocument);
    if (newDocument) {
        canvas->resetView();
        commands.select->setChecked(true);
        canvas->setTool(Canvas::Tool::Select);
        canvas->setFocus();
    }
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
    setWindowTitle(filename + "[*]   —   GraphType");
    setWindowModified(draft || document != saved);
    title->setToolTip(filename);
    title->setText(title->fontMetrics().elidedText(filename, Qt::ElideMiddle, 210)
                   + (isWindowModified() ? "  •" : ""));

    canvas->setEnabled(!draft);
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
    dialog->setAttribute(Qt::WA_DeleteOnClose);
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
    dialog->open();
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
    submit({{"op", "append"}, {"source", declaration}}, [this, name, declaration](bool ok) {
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
