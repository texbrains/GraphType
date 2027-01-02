#include "studio.h"
#include "theme.h"
#include "diagnostics.h"
#include "canvas/canvas.h"
#include "editor/source_editor.h"

#include <QApplication>
#include <QComboBox>
#include <QDateTime>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QLabel>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QTabWidget>
#include <QVBoxLayout>

void Studio::start(const QString &directory, const QString &filename) {
    autosave = std::make_unique<Autosave>(directory);
    connect(autosave.get(), &Autosave::scheduled, recoveryStatus, &QWidget::hide);
    connect(autosave.get(), &Autosave::saved, this, [this] {
        recoveryStatus->setText(tr("Recovery copy saved"));
        recoveryStatus->setToolTip(tr("Use Save to write the drawing to its file."));
        Theme::setTone(recoveryStatus, "muted");
        recoveryStatus->show();
        if (feedback) feedback->resolve("autosave.failed");
    });
    connect(autosave.get(), &Autosave::failed, this, [this](const QString &error) {
        recoveryStatus->setText(tr("Recovery copy error"));
        recoveryStatus->setToolTip(error);
        Theme::setTone(recoveryStatus, "error");
        recoveryStatus->show();
        showNotice(error, true, "autosave.failed");
    });
    connect(qApp, &QApplication::applicationStateChanged, this, [this](Qt::ApplicationState state) {
        if (state != Qt::ApplicationActive)
            autosave->flush();
    });
    connect(qApp, &QApplication::aboutToQuit, autosave.get(), &Autosave::flushForExit);
    auto ready = [this, filename] {
        QTimer::singleShot(0, this, [this, filename] {
            if (!filename.isEmpty())
                openFile(filename);
            else if (!session.busy() && path.isEmpty())
                showRecovery(true);
        });
    };
    if (document.isEmpty())
        connect(&session, &Session::committed, this, ready, Qt::SingleShotConnection);
    else
        ready();
    updateCommands();
}

void Studio::showRecovery(bool startup) {
    auto copies = autosave->available();
    if (copies.isEmpty()) {
        if (!startup)
            showNotice(tr("No drawings are waiting for recovery."));
        return;
    }
    QDialog dialog(this);
    dialog.setObjectName("recoveryDialog");
    dialog.setWindowTitle(tr("Recover drawings"));
    dialog.resize(720, 590);
    auto *layout = new QVBoxLayout(&dialog);
    auto *list = new QComboBox;
    list->setObjectName("recoveryList");
    list->setAccessibleName(tr("Recovery copies"));
    layout->addWidget(list);
    auto *info = new QLabel;
    info->setWordWrap(true);
    info->setTextFormat(Qt::PlainText);
    info->setObjectName("recoveryInfo");
    layout->addWidget(info);
    auto *tabs = new QTabWidget;
    auto *canvas = new Canvas(tabs);
    canvas->setAttribute(Qt::WA_TransparentForMouseEvents);
    auto *text = new QPlainTextEdit;
    text->setObjectName("recoverySource");
    text->setReadOnly(true);
    tabs->addTab(canvas, tr("Confirmed drawing"));
    tabs->addTab(text, tr("Source"));
    layout->addWidget(tabs, 1);
    auto *buttons = new QDialogButtonBox;
    auto *discard = buttons->addButton(tr("Discard copy…"), QDialogButtonBox::DestructiveRole);
    discard->setObjectName("discardCopy");
    auto *later = buttons->addButton(tr("Later"), QDialogButtonBox::RejectRole);
    auto *restore = buttons->addButton(tr("Recover as new drawing"), QDialogButtonBox::AcceptRole);
    restore->setObjectName("recoverCopy");
    restore->setDefault(true);
    layout->addWidget(buttons);
    connect(later, &QPushButton::clicked, &dialog, &QDialog::reject);
    connect(restore, &QPushButton::clicked, &dialog, &QDialog::accept);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);

    // Validate and render with a separate session. Merely inspecting (or
    // rejecting) a recovery file must not modify the open document or history.
    Session preview;
    preview.setPresenter([canvas](const QJsonObject &frame) { return canvas->display(frame); });
    auto error = [info](const QString &reason) {
        Diagnostics::event("recovery.preview_failed", "warning");
        info->setText(reason);
    };
    connect(&preview, &Session::problem, &dialog, error);
    connect(&preview, &Session::interrupted, &dialog, error);
    for (const auto &copy : copies) {
        const auto file = QFileInfo(copy->filename);
        list->addItem(tr("%1  ·  %2").arg(QLocale().toString(file.lastModified(), QLocale::ShortFormat),
                                        tr("Copy %1").arg(list->count() + 1)));
    }
    QJsonObject contents;
    auto select = [&](int index) {
        if (index < 0)
            return;
        restore->setEnabled(false);
        tabs->setCurrentIndex(1);
        tabs->setTabEnabled(0, false);
        text->clear();
        const auto &file = copies.at(index)->filename;
        const auto problem = readObject(file, contents, DocumentIo::maxRecoveryBytes);
        if (!problem.isEmpty())
            return error(tr("Cannot read this copy. %1").arg(problem));
        const auto inputs = contents.value("document").toObject();
        const auto draft = contents.value("draft");
        const auto origin = contents.value("origin");
        if (!inputs.value("source").isString() || !origin.isString()
            || (!draft.isUndefined() && !draft.isString()))
            return error(tr("This recovery copy is incomplete."));
        if (!QStringView(origin.toString()).isValidUtf16()
            || !SourceEditor::losslessInput(inputs.value("source").toString())
            || (draft.isString() && !SourceEditor::losslessInput(draft.toString())))
            return error(SourceEditor::unsafeInputMessage());
        const auto name = origin.toString().isEmpty() ? tr("Untitled") : origin.toString();
        info->setText(name + "\n" + tr("Recover to a new drawing. The original file will stay unchanged."));
        const auto previewText = draft.toString(inputs.value("source").toString());
        constexpr qsizetype previewCharacters = 64 * 1024;
        if (previewText.size() > previewCharacters)
            info->setText(info->text() + "\n" + tr("The preview shows only the beginning. The full source and draft will be recovered."));
        text->setPlainText(previewText.left(previewCharacters));
        tabs->setTabText(1, draft.isString() ? tr("Unapplied draft") : tr("Source"));
        list->setEnabled(false);
        discard->setEnabled(false);
        preview.submit({{"op", "open"}, {"document", inputs}}, [=](bool ok) {
            list->setEnabled(true);
            discard->setEnabled(true);
            restore->setEnabled(ok);
            if (ok) {
                tabs->setTabEnabled(0, true);
                tabs->setCurrentIndex(0);
            }
        });
    };
    connect(list, &QComboBox::currentIndexChanged, &dialog, select);
    connect(discard, &QPushButton::clicked, &dialog, [&] {
        QMessageBox confirm(QMessageBox::Warning, tr("Discard copy"), tr("Permanently remove this recovery copy?"),
                            QMessageBox::Discard | QMessageBox::Cancel, &dialog);
        confirm.setDefaultButton(QMessageBox::Cancel);
        if (confirm.exec() != QMessageBox::Discard)
            return;
        const auto index = list->currentIndex();
        if (const auto failure = copies.at(index)->remove(); !failure.isEmpty())
            return error(failure);
        copies.removeAt(index);
        if (copies.isEmpty())
            dialog.reject();
        else
            list->removeItem(index);
    });
    select(0);
    if (dialog.exec() == QDialog::Accepted && restore->isEnabled())
        recover(copies.at(list->currentIndex()), contents);
}

void Studio::recover(RecoveryCopy copy, const QJsonObject &contents) {
    session.enqueue([this, copy, contents](Step step) {
        confirmClose(step, [this, step, copy, contents](bool proceed) {
            if (!proceed)
                return step.finish(false);
            step.request({{"op", "open"}, {"document", contents["document"]}},
                         [this, step, copy, contents](const QJsonObject &reply) {
                if (!reply["ok"].toBool()) {
                    Diagnostics::event("recovery.failed", "warning");
                    return step.finish(false);
                }
                autosave->adopt(copy, contents);
                recoveredFrom = contents["origin"].toString();
                if (contents.contains("draft")) {
                    auto cursor = source->textCursor();
                    cursor.select(QTextCursor::Document);
                    cursor.insertText(SourceEditor::editorText(contents["draft"].toString()));
                    source->setTextCursor(cursor);
                    source->setFocus();
                }
                updateControls();
                Diagnostics::event("recovery.succeeded");
                step.finish(true);
            });
        });
    });
}
