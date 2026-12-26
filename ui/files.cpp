#include "studio.h"

#include <QCloseEvent>
#include <QFileDialog>
#include <QFileInfo>
#include <QJsonDocument>
#include <QMessageBox>
#include <QPushButton>
#include <QSaveFile>

bool Studio::confirmClose() {
    if (!isWindowModified())
        return true;

    const auto prompt = pending() ? tr("Apply the source changes and save the drawing?")
                                  : tr("Save changes to the drawing?");
    QMessageBox dialog(QMessageBox::Question, "GraphType", prompt, QMessageBox::NoButton, this);
    auto *store = dialog.addButton(tr("Save"), QMessageBox::AcceptRole);
    auto *discard = dialog.addButton(tr("Discard changes"), QMessageBox::DestructiveRole);
    dialog.addButton(tr("Cancel"), QMessageBox::RejectRole);
    dialog.setDefaultButton(store);
    dialog.exec();
    return dialog.clickedButton() == discard || (dialog.clickedButton() == store && save(false));
}

void Studio::closeEvent(QCloseEvent *event) {
    if (!confirmClose())
        event->ignore();
}

void Studio::open() {
    const auto filename = QFileDialog::getOpenFileName(this, tr("Open drawing"), {}, "GraphType (*.json)");
    openFile(filename);
}

bool Studio::openFile(const QString &filename) {
    if (filename.isEmpty() || !confirmClose())
        return false;
    QFile file(filename);
    if (!file.open(QIODevice::ReadOnly)) {
        showNotice(file.errorString(), true);
        return false;
    }
    const QByteArray bytes = file.readAll();
    if (file.error() != QFileDevice::NoError) {
        showNotice(file.errorString(), true);
        return false;
    }
    if (!bytes.isValidUtf8()) {
        showNotice(tr("The drawing must use UTF-8 encoding."), true);
        return false;
    }
    QJsonParseError error;
    const auto doc = QJsonDocument::fromJson(bytes, &error);
    if (!doc.isObject()) {
        showNotice(error.error == QJsonParseError::NoError
                       ? tr("The drawing must be a JSON object.")
                       : tr("Could not read the drawing. %1").arg(error.errorString()), true);
        return false;
    }
    if (!submit({{"op", "open"}, {"document", doc.object()}}))
        return false;
    path = filename;
    saved = document;
    updateControls();
    return true;
}

bool Studio::write(const QString &filename, const QByteArray &bytes) {
    QSaveFile file(filename);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
        showNotice(tr("Could not save the file. %1").arg(file.errorString()), true);
        return false;
    }
    return true;
}

bool Studio::save(bool copy) {
    auto filename = path;
    if (copy || filename.isEmpty())
        filename = QFileDialog::getSaveFileName(this, tr("Save drawing"), "figure.json", "GraphType (*.json)");
    return saveFile(filename);
}

bool Studio::saveFile(const QString &filename) {
    if (filename.isEmpty() || !apply())
        return false;
    if (!write(filename, QJsonDocument(document).toJson()))
        return false;
    path = filename;
    saved = document;
    updateControls();
    return true;
}

void Studio::exportSvg() {
    const auto filename = QFileDialog::getSaveFileName(this, tr("Export SVG"), "figure.svg", "SVG (*.svg)");
    exportFile(filename);
}

bool Studio::exportFile(const QString &filename) {
    if (filename.isEmpty() || pending())
        return false;
    if (!path.isEmpty() && QFileInfo(filename) == QFileInfo(path)) {
        showNotice(tr("Choose a different file to avoid overwriting the drawing."), true);
        return false;
    }
    const auto output = session.request({{"op", "export"}});
    if (!output["ok"].toBool()) {
        showNotice(output["error"].toString(), true);
        return false;
    }
    if (!write(filename, output["svg"].toString().toUtf8()))
        return false;
    showNotice(tr("Exported %1").arg(filename));
    return true;
}
