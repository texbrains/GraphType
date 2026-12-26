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
    return source->toPlainText() != state["source"].toString();
}

bool Studio::apply() {
    return !pending() || submit({{"op", "apply"}, {"source", source->toPlainText()}});
}

bool Studio::submit(const QJsonObject &command, bool preview) {
    const auto reply = session.request(command);
    if (!reply["ok"].toBool()) {
        if (command["op"] == "move")
            canvas->display(state);
        showNotice(reply["error"].toString(), true);
        return false;
    }
    if (!canvas->display(reply)) {
        showNotice(tr("Could not display the generated SVG."), true);
        return false;
    }

    if (preview) {
        showNotice(QString("%1   (%2, %3)").arg(command["name"].toString())
                       .arg(command["x"].toDouble(), 0, 'f', 3)
                       .arg(command["y"].toDouble(), 0, 'f', 3));
        return true;
    }

    state = reply;
    const QSignalBlocker block(source);
    auto cursor = source->textCursor();
    const int position = cursor.position();
    source->setPlainText(state["source"].toString());
    cursor = source->textCursor();
    cursor.setPosition(qMin(position, source->document()->characterCount() - 1));
    source->setTextCursor(cursor);
    listObjects();
    updateControls();
    return true;
}

void Studio::showNotice(const QString &message, bool problem) {
    notice->setStyleSheet(problem ? "color: #a1441b" : "color: #53677b");
    notice->setText(message);
}

void Studio::updateControls() {
    bool draft = pending();
    auto filename = path.isEmpty() ? tr("Untitled") : QFileInfo(path).fileName();
    setWindowTitle(filename + "[*]   —   GraphType");
    setWindowModified(draft || state["document"].toObject() != saved);

    canvas->setEnabled(!draft);
    fit->setEnabled(!draft && !state["document"].toObject()["frame"].isUndefined());
    restore->setEnabled(draft);
    applyButton->setEnabled(draft);
    exportButton->setEnabled(!draft);
    undo->setEnabled(!draft && state["canUndo"].toBool());
    redo->setEnabled(!draft && state["canRedo"].toBool());
    color->setEnabled(!draft && objects->currentItem());
    rename->setEnabled(color->isEnabled());
    const auto count = objects->topLevelItemCount();
    summary->setText(count == 1 ? tr("1 object") : tr("%n objects", nullptr, count));
    if (draft) {
        showNotice(tr("Apply your source changes to update the canvas."), true);
        return;
    }
    QStringList warnings;
    for (auto warning : state["warnings"].toArray())
        warnings << warning.toString();
    if (!warnings.isEmpty())
        showNotice(warnings.join("  ·  "), true);
    else
        showNotice(canvas->instruction());
}

void Studio::addObject(const QString &prefix, const QString &expression) {
    const auto existing = state["document"].toObject()["objects"].toObject();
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
    if (submit({{"op", "append"}, {"source", name + " = " + expression}}))
        objects->setCurrentItem(objects->findItems(name, Qt::MatchExactly).first());
}

void Studio::listObjects() {
    const QSignalBlocker block(objects);
    auto *current = objects->currentItem();
    auto id = current ? current->data(0, Qt::UserRole) : QVariant();
    objects->clear();
    const QHash<QString, QString> labels{
        {"point", tr("Free point")}, {"triangle", tr("Triangle")}, {"midpoint", tr("Midpoint")},
        {"circle", tr("Circle")}, {"segment", tr("Segment")}, {"incircle", tr("Incircle")},
        {"circumcircle", tr("Circumcircle")}
    };
    for (auto entry : state["objects"].toArray()) {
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
    const auto shade = QColorDialog::getColor(original, this, tr("Object color"));
    if (shade.isValid() && shade != original)
        submit({{"op", "style"}, {"name", item->text(0)}, {"color", shade.name()}});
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
