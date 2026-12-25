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

    const auto prompt = pending() ? "源码尚未应用。要应用修改并保存图稿吗？" : "要保存图稿的修改吗？";
    QMessageBox dialog(QMessageBox::Question, "GraphType", prompt, QMessageBox::NoButton, this);
    auto *store = dialog.addButton("保存", QMessageBox::AcceptRole);
    auto *discard = dialog.addButton("放弃修改", QMessageBox::DestructiveRole);
    dialog.addButton("取消", QMessageBox::RejectRole);
    dialog.setDefaultButton(store);
    dialog.exec();
    return dialog.clickedButton() == discard || (dialog.clickedButton() == store && save(false));
}

void Studio::closeEvent(QCloseEvent *event) {
    if (!confirmClose())
        event->ignore();
}

void Studio::open() {
    const auto filename = QFileDialog::getOpenFileName(this, "打开图稿", {}, "GraphType (*.json)");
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
        showNotice("图稿需要使用 UTF-8 编码。", true);
        return false;
    }
    QJsonParseError error;
    const auto doc = QJsonDocument::fromJson(bytes, &error);
    if (!doc.isObject()) {
        showNotice(error.error == QJsonParseError::NoError ? "图稿必须是 JSON 对象。"
                                                         : "无法读取图稿。" + error.errorString(), true);
        return false;
    }
    if (!submit({{"op", "open"}, {"document", doc.object()}}))
        return false;
    path = filename;
    saved = state["document"].toObject();
    updateControls();
    return true;
}

bool Studio::write(const QString &filename, const QByteArray &bytes) {
    QSaveFile file(filename);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
        showNotice("写入失败。" + file.errorString(), true);
        return false;
    }
    return true;
}

bool Studio::save(bool copy) {
    auto filename = path;
    if (copy || filename.isEmpty())
        filename = QFileDialog::getSaveFileName(this, "保存图稿", "figure.json", "GraphType (*.json)");
    return saveFile(filename);
}

bool Studio::saveFile(const QString &filename) {
    if (filename.isEmpty() || !apply())
        return false;
    if (!write(filename, QJsonDocument(state["document"].toObject()).toJson()))
        return false;
    path = filename;
    saved = state["document"].toObject();
    updateControls();
    return true;
}

void Studio::exportSvg() {
    const auto filename = QFileDialog::getSaveFileName(this, "导出矢量图", "figure.svg", "SVG (*.svg)");
    exportFile(filename);
}

bool Studio::exportFile(const QString &filename) {
    if (filename.isEmpty() || pending())
        return false;
    if (!path.isEmpty() && QFileInfo(filename) == QFileInfo(path)) {
        showNotice("请将 SVG 保存到其他文件，以免覆盖图稿。", true);
        return false;
    }
    if (!write(filename, state["svg"].toString().toUtf8()))
        return false;
    showNotice("已导出 " + filename);
    return true;
}
