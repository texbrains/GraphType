#include "studio.h"
#include "canvas.h"

#include <QColorDialog>
#include <QFileInfo>
#include <QInputDialog>
#include <QKeyEvent>
#include <QLabel>
#include <QPainter>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QSignalBlocker>
#include <QTreeWidget>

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

void Studio::movePoint(const QString &name, double x, double y, bool preview) {
    // Coalesce only the unsubmitted preview. Each release ends a gesture
    // and must survive further input until the engine has committed it.
    if (!moves.empty() && moves.back().value("preview").toBool())
        moves.pop_back();
    dragging = preview;
    moves.push_back({{"op", "move"}, {"name", name}, {"x", x}, {"y", y}, {"preview", preview}});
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
        source->setReadOnly(false);
        canvas->setAttribute(Qt::WA_TransparentForMouseEvents, false);
        applyButton->setEnabled(pending());
        restore->setEnabled(applyButton->isEnabled());
        return;
    }

    active = true;
    if (!source->isReadOnly()) {
        source->setReadOnly(true);
        applyButton->setEnabled(false);
        restore->setEnabled(false);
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
            const auto error = ok ? tr("Could not display the generated SVG.") : reply["error"].toString();
            // A rejected release must restore the accepted scene. A missing
            // base also invalidates the document patch, so recover both together.
            if ((ok && !reply["reset"].toBool()) || (!ok && !preview && command["op"] == "move")) {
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
            const auto x = command["x"].toDouble();
            const auto y = command["y"].toDouble();
            showNotice(QString("%1   (%2, %3)").arg(command["name"].toString())
                           .arg(x, 0, 'f', 3).arg(y, 0, 'f', 3));
            emit previewApplied(x, y);
        } else {
            updateDocument(reply);
            updateControls();
        }
        // QWidget::update schedules painting. Start the next request now,
        // before the event loop paints the frame we just accepted.
        done(true);
    });
}

void Studio::updateDocument(const QJsonObject &reply) {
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
                auto item = row.toObject();
                const auto name = item.take("name").toString();
                item.remove("kind");
                items.insert(name, item);
            }
            document["objects"] = items;
        }
    }
    if (reply.contains("objects"))
        listObjects(reply["objects"].toArray());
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
}

void Studio::showNotice(const QString &message, bool problem) {
    const auto style = problem ? "color: #a1441b" : "color: #53677b";
    if (notice->styleSheet() != style)
        notice->setStyleSheet(style);
    notice->setText(message);
}

void Studio::updateControls() {
    bool draft = pending();
    auto filename = path.isEmpty() ? tr("Untitled") : QFileInfo(path).fileName();
    setWindowTitle(filename + "[*]   —   GraphType");
    setWindowModified(draft || document != saved);

    canvas->setEnabled(!draft);
    fit->setEnabled(!draft && document.contains("frame"));
    restore->setEnabled(draft && !active);
    applyButton->setEnabled(draft && !active);
    exportButton->setEnabled(!draft);
    undo->setEnabled(!draft && canUndo);
    redo->setEnabled(!draft && canRedo);
    color->setEnabled(!draft && objects->currentItem());
    rename->setEnabled(color->isEnabled());
    const auto count = objects->topLevelItemCount();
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
    submit({{"op", "append"}, {"source", name + " = " + expression}}, [this, name](bool ok) {
        if (ok)
            objects->setCurrentItem(objects->findItems(name, Qt::MatchExactly).first());
    });
}

void Studio::listObjects(const QJsonArray &rows) {
    const QSignalBlocker block(objects);
    auto *current = objects->currentItem();
    auto id = current ? current->data(0, Qt::UserRole) : QVariant();
    objects->clear();
    const QHash<QString, QString> labels{
        {"point", tr("Free point")}, {"triangle", tr("Triangle")}, {"midpoint", tr("Midpoint")},
        {"circle", tr("Circle")}, {"segment", tr("Segment")}, {"incircle", tr("Incircle")},
        {"circumcircle", tr("Circumcircle")}
    };
    for (auto entry : rows) {
        const auto object = entry.toObject();
        auto kind = object["kind"].toString();
        auto *item = new QTreeWidgetItem(objects, {object["name"].toString(), labels.value(kind, kind)});
        item->setData(0, Qt::UserRole, object["id"].toVariant());
        QColor value(object["color"].toString());
        item->setData(0, Qt::UserRole + 1, value);
        item->setForeground(1, QColor("#62748b"));
        QPixmap icon(32, 32);
        icon.fill(Qt::transparent);
        QPainter brush(&icon);
        brush.setRenderHint(QPainter::Antialiasing);
        brush.setPen(Qt::NoPen);
        brush.setBrush(value);
        brush.drawEllipse(QRect(4, 4, 24, 24));
        brush.end();
        item->setIcon(0, QIcon(icon));
        if (item->data(0, Qt::UserRole) == id)
            objects->setCurrentItem(item);
    }
    if (!objects->currentItem())
        objects->setCurrentItem(objects->topLevelItem(0));
}

void Studio::renameObject() {
    const auto name = objects->currentItem()->text(0);
    bool ok;
    const auto replacement = QInputDialog::getText(this, tr("Rename object"),
                                                    tr("New name for this object and all references"),
                                                    QLineEdit::Normal, name, &ok);
    if (ok && replacement != name)
        submit({{"op", "rename"}, {"name", name}, {"to", replacement}});
}

void Studio::chooseColor() {
    auto *item = objects->currentItem();
    const auto original = item->data(0, Qt::UserRole + 1).value<QColor>();
    const auto name = item->text(0);
    const auto shade = QColorDialog::getColor(original, this, tr("Object color"));
    if (shade.isValid() && shade != original)
        submit({{"op", "style"}, {"name", name}, {"color", shade.name()}});
}

// With a draft, Ctrl+Z belongs to the text editor. Otherwise it changes the whole figure.
bool Studio::eventFilter(QObject *watched, QEvent *event) {
    if (watched == source && event->type() == QEvent::KeyPress) {
        auto *key = static_cast<QKeyEvent *>(event);
        if (key->modifiers().testFlag(Qt::ControlModifier) &&
            (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter)) {
            applyButton->click();
            return true;
        }
        if (!pending() && (key->matches(QKeySequence::Undo) || key->matches(QKeySequence::Redo))) {
            (key->matches(QKeySequence::Undo) ? undo : redo)->click();
            return true;
        }
    }
    return QWidget::eventFilter(watched, event);
}
