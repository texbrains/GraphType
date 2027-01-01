#include "studio.h"
#include "native_file.h"
#include "file_association.h"

#include <QDragEnterEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QFileInfo>
#include <QMessageBox>
#include <QMimeData>
#include <QPushButton>
#include <QTimer>
#include <QUrl>

using NativeFile::nativeFile;

void Studio::registerFileAssociation() {
    const auto result = FileAssociation::registerCurrentApp();
    if (!result.ok) {
        showNotice(tr("Could not register the .gtype file type. %1").arg(result.detail), true);
        return;
    }
    if (result.existingDefault)
        showNotice(tr("GraphType is registered. Your existing default application was preserved. Use Windows Open with to choose GraphType."));
    else
        showNotice(tr("GraphType is registered to open .gtype files."));
}

bool Studio::handleFileDrag(QEvent *event) {
    if (event->type() != QEvent::DragEnter && event->type() != QEvent::DragMove && event->type() != QEvent::Drop)
        return false;
    auto *drop = static_cast<QDropEvent *>(event);
    const auto *mime = drop->mimeData();
    if (!mime || !mime->hasUrls())
        return false;
    QStringList files;
    const auto urls = mime->urls();
    // Only local native drawings are accepted, never mixed or remote URL
    // packages. Always request CopyAction: the original file is untouched.
    bool valid = !urls.isEmpty() && urls.size() <= 16 && drop->possibleActions().testFlag(Qt::CopyAction);
    for (const auto &url : urls) {
        if (!valid)
            break;
        const QFileInfo file(url.toLocalFile());
        if (!url.isLocalFile() || !file.isFile() || !nativeFile(file.fileName())) {
            valid = false;
            break;
        }
        const auto absolute = file.absoluteFilePath();
        if (!files.contains(absolute))
            files.append(absolute);
    }
    if (!valid || files.isEmpty()) {
        drop->ignore();
        return true;
    }
    drop->setDropAction(Qt::CopyAction);
    drop->accept();
    if (event->type() == QEvent::Drop)
        QTimer::singleShot(0, this, [this, files] { dropFiles(files); });
    return true;
}

void Studio::dragEnterEvent(QDragEnterEvent *event) {
    if (!handleFileDrag(event))
        QWidget::dragEnterEvent(event);
}

void Studio::dragMoveEvent(QDragMoveEvent *event) {
    if (!handleFileDrag(event))
        QWidget::dragMoveEvent(event);
}

void Studio::dropEvent(QDropEvent *event) {
    if (!handleFileDrag(event))
        QWidget::dropEvent(event);
}

void Studio::dropFiles(const QStringList &filenames) {
    if (filenames.isEmpty())
        return;
    if (session.state() != Session::State::Online) {
        showNotice(tr("The drawing engine is unavailable. Open the file in a new window or restart the engine."), true);
        // Offer a separate process instead of discarding the confirmed drawing.
        QMessageBox dialog(QMessageBox::Question, tr("Open dropped drawing"),
            tr("The current drawing engine is unavailable. Open the dropped files in new windows?"),
            QMessageBox::Yes | QMessageBox::Cancel, this);
        dialog.setDefaultButton(QMessageBox::Cancel);
        if (dialog.exec() == QMessageBox::Yes)
            for (const auto &filename : filenames)
                emit openInNewWindowRequested(filename);
        return;
    }
    session.enqueue([this, filenames](Step step) {
        const bool single = filenames.size() == 1;
        const bool pristine = path.isEmpty() && !isWindowModified() && !pending()
            && document["source"].toString().trimmed().isEmpty() && document["objects"].toObject().isEmpty();
        if (single && pristine) {
            loadDrawing(filenames.first(), step);
            return;
        }
        QStringList names;
        for (const auto &file : filenames)
            names.append(QFileInfo(file).fileName());
        QMessageBox dialog(QMessageBox::Question, tr("Open dropped drawing"),
            single ? tr("How would you like to open %1?").arg(names.first())
                   : tr("Open %1 dropped drawings in separate windows?").arg(names.size()),
            QMessageBox::NoButton, this);
        dialog.setOption(QMessageBox::Option::DontUseNativeDialog);
        dialog.setObjectName("dropDrawingDialog");
        dialog.setTextFormat(Qt::PlainText);
        dialog.setInformativeText(single
            ? tr("Open separately to keep this drawing unchanged, replace it after checking unsaved changes, or append editable objects without overwriting names.")
                + (pending() ? "\n" + tr("Apply or revert the source changes first.") : QString())
            : names.join("\n"));
        auto *newWindow = dialog.addButton(single ? tr("Open in new window") : tr("Open in new windows"),
                                            QMessageBox::AcceptRole);
        newWindow->setObjectName("dropNewWindow");
        QPushButton *replace = nullptr;
        QPushButton *append = nullptr;
        if (single) {
            replace = dialog.addButton(tr("Replace current drawing"), QMessageBox::DestructiveRole);
            replace->setObjectName("dropReplace");
            append = dialog.addButton(tr("Append to current drawing"), QMessageBox::ActionRole);
            append->setObjectName("dropAppend");
            append->setEnabled(!pending());
        }
        auto *cancel = dialog.addButton(tr("Cancel"), QMessageBox::RejectRole);
        cancel->setObjectName("dropCancel");
        dialog.setDefaultButton(newWindow);
        dialog.setEscapeButton(cancel);
        connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
        dialog.exec();
        if (!step.current())
            return;
        auto *choice = dialog.clickedButton();
        if (choice == newWindow) {
            for (const auto &filename : filenames)
                emit openInNewWindowRequested(filename);
            step.finish(true);
        } else if (replace && choice == replace) {
            const auto filename = filenames.first();
            confirmClose(step, [this, filename, step](bool ok) {
                if (ok)
                    loadDrawing(filename, step);
                else
                    step.finish(false);
            });
        } else if (append && choice == append) {
            appendDrawing(filenames.first(), step);
        } else {
            step.finish(false);
        }
    });
}
