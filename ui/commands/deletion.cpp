#include "studio.h"
#include "inspector.h"

#include <QMessageBox>
#include <QPushButton>

namespace {
QStringList names(const QJsonValue &value) {
    QStringList result;
    for (const auto entry : value.toArray())
        result.append(entry.toString());
    return result;
}
}

void Studio::checkDependencies(DependencyAction action) {
    const auto selected = panel->selectedNames();
    if (selected.size() > 1 && action == DependencyAction::Delete) {
        session.enqueue([this, selected](Step step) {
            step.request({{"op", "dependencies"}, {"names", QJsonArray::fromStringList(selected)}},
                         [this, selected, step](const QJsonObject &reply) {
                if (!reply["ok"].toBool()) {
                    step.finish(false);
                    return;
                }
                const auto children = names(reply["dependents"]);
                const auto locked = names(reply["locked"]);
                if (children.isEmpty() && locked.isEmpty())
                    step.edit({{"op", "deleteMany"}, {"names", QJsonArray::fromStringList(selected)}});
                else
                    confirmMultiDeletion(selected, children, locked, names(reply["helpers"]), step);
            });
        });
        return;
    }
    if (selected.size() != 1)
        return;
    const auto name = selected.first();
    // Keep a destructive decision and the check it relies on in the same job.
    session.enqueue([this, name, action](Step step) {
        step.request({{"op", "dependencies"}, {"name", name}}, [this, name, action, step](const QJsonObject &reply) {
            if (!reply["ok"].toBool()) {
                step.finish(false);
                return;
            }
            const auto children = names(reply["dependents"]);
            if (action == DependencyAction::Inspect) {
                showDependents(name, children, names(reply["inputs"]));
                step.finish(true);
            } else if (children.isEmpty()) {
                step.edit({{"op", "delete"}, {"name", name}});
            } else {
                confirmDeletion(name, children, names(reply["locked"]), names(reply["helpers"]), step);
            }
        });
    });
}

void Studio::confirmDeletion(const QString &name, const QStringList &children,
                             const QStringList &locked, const QStringList &helpers, Step step) {
    auto *box = new QMessageBox(this);
    box->setOption(QMessageBox::Option::DontUseNativeDialog);
    box->setObjectName("deleteConfirmation");
    box->setAttribute(Qt::WA_DeleteOnClose);
    box->setWindowTitle(commands.deleteObject->text());
    box->setIcon(QMessageBox::Warning);
    box->setTextFormat(Qt::PlainText);
    box->setText(locked.isEmpty() ? tr("Delete %1 and its dependent objects?").arg(name)
                                  : tr("Cannot delete %1 while dependent objects are locked.").arg(name));
    const auto affected = children.join(", ");
    const auto blockers = locked.join(", ");
    QString info = tr("Dependent objects (%1)").arg(children.size()) + "\n" + affected;
    if (!locked.isEmpty())
        info += "\n\n" + tr("Unlock these objects first") + "\n" + blockers;
    if(!helpers.isEmpty())info += "\n\n"+tr("Unused automatic points also removed (%1)").arg(helpers.size())+"\n"+helpers.join(", ");
    if (info.size() > 260) {
        box->setDetailedText(info);
        const auto &list = locked.isEmpty() ? affected : blockers;
        info = (locked.isEmpty() ? tr("Dependent objects (%1)").arg(children.size())
                                 : tr("Unlock these objects first")) + "\n" + list.left(160);
        if (list.size() > 160)
            info += "…";
    }
    box->setInformativeText(info);
    QPushButton *remove = nullptr;
    if (locked.isEmpty()) {
        remove = box->addButton(tr("Delete all"), QMessageBox::DestructiveRole);
        remove->setObjectName("deleteAll");
    }
    QPushButton *hide = nullptr;
    if (!document["objects"].toObject().value(name).toObject().value("hidden").toBool()) {
        hide = box->addButton(tr("Hide object"), QMessageBox::ActionRole);
        hide->setObjectName("hideInstead");
    }
    auto *cancel = box->addButton(tr("Cancel"), QMessageBox::RejectRole);
    cancel->setObjectName("cancelDelete");
    box->setDefaultButton(cancel);
    box->setEscapeButton(cancel);
    connect(box, &QDialog::finished, this, [this, name, box, remove, hide, step] {
        if (remove && box->clickedButton() == remove)
            step.edit({{"op", "delete"}, {"name", name}, {"cascade", true}});
        else if (hide && box->clickedButton() == hide)
            step.edit({{"op", "visibility"}, {"name", name}, {"visible", false}});
        else
            step.finish(false);
    });
    connect(&session, &Session::interrupted, box, &QDialog::reject);
    box->open();
}


void Studio::confirmMultiDeletion(const QStringList &selection, const QStringList &children,
                                  const QStringList &locked, const QStringList &helpers, Step step) {
    auto *box = new QMessageBox(this);
    box->setOption(QMessageBox::Option::DontUseNativeDialog);
    box->setObjectName("deleteConfirmation");
    box->setAttribute(Qt::WA_DeleteOnClose);
    box->setWindowTitle(commands.deleteObject->text());
    box->setIcon(QMessageBox::Warning);
    box->setTextFormat(Qt::PlainText);
    box->setText(locked.isEmpty() ? tr("Delete %1 selected objects and %2 additional dependent objects?")
                                    .arg(selection.size()).arg(children.size())
                                  : tr("Cannot delete the selection while selected or dependent objects are locked."));
    QString info = tr("Dependent objects (%1)").arg(children.size()) + "\n" + children.join(", ");
    if (!locked.isEmpty())
        info += "\n\n" + tr("Unlock these objects first") + "\n" + locked.join(", ");
    if(!helpers.isEmpty())info += "\n\n"+tr("Unused automatic points also removed (%1)").arg(helpers.size())+"\n"+helpers.join(", ");
    if (info.size() > 260) {
        box->setDetailedText(info);
        info = info.left(160) + QStringLiteral("...");
    }
    box->setInformativeText(info);
    QPushButton *remove = nullptr;
    if (locked.isEmpty()) {
        remove = box->addButton(tr("Delete all"), QMessageBox::DestructiveRole);
        remove->setObjectName("deleteAll");
    }
    auto *hide = box->addButton(tr("Hide selected objects"), QMessageBox::ActionRole);
    hide->setObjectName("hideInstead");
    auto *cancel = box->addButton(tr("Cancel"), QMessageBox::RejectRole);
    cancel->setObjectName("cancelDelete");
    box->setDefaultButton(cancel);
    box->setEscapeButton(cancel);
    connect(box, &QDialog::finished, this, [selection, box, remove, hide, step] {
        if (remove && box->clickedButton() == remove)
            step.edit({{"op", "deleteMany"}, {"names", QJsonArray::fromStringList(selection)}, {"cascade", true}});
        else if (box->clickedButton() == hide) {
            QJsonArray edits;
            for (const auto &name : selection)
                edits.append(QJsonObject{{"op", "visibility"}, {"name", name}, {"visible", false}});
            step.edit({{"op", "batch"}, {"edits", edits}});
        } else
            step.finish(false);
    });
    connect(&session, &Session::interrupted, box, &QDialog::reject);
    box->open();
}
