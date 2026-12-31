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
    const auto name = panel->nameOf(panel->selectedId());
    // Keep a destructive decision and the check it relies on in the same job.
    enqueue([this, name, action](Completion finish) {
        session.request({{"op", "dependencies"}, {"name", name}}, [this, name, action, finish](const QJsonObject &reply) {
            if (!reply["ok"].toBool()) {
                showNotice(reply["error"].toString(), true);
                finish(false);
                return;
            }
            const auto children = names(reply["dependents"]);
            if (action == DependencyAction::Inspect) {
                showDependents(name, children);
                finish(true);
            } else if (children.isEmpty()) {
                edit({{"op", "delete"}, {"name", name}}, finish);
            } else {
                confirmDeletion(name, children, names(reply["locked"]), finish);
            }
        });
    });
}

void Studio::confirmDeletion(const QString &name, const QStringList &children,
                             const QStringList &locked, Completion finish) {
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
    connect(box, &QDialog::finished, this, [this, name, box, remove, hide, finish] {
        if (remove && box->clickedButton() == remove)
            edit({{"op", "delete"}, {"name", name}, {"cascade", true}}, finish);
        else if (hide && box->clickedButton() == hide)
            edit({{"op", "visibility"}, {"name", name}, {"visible", false}}, finish);
        else
            finish(false);
    });
    box->open();
}
