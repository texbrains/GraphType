#include "studio.h"
#include "native_file.h"
#include "diagnostics.h"
#include "canvas/canvas.h"
#include "inspector.h"
#include "editor/source_editor.h"

#include <QCloseEvent>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QMessageBox>
#include <QPushButton>

#include <utility>

using NativeFile::nativeFile;

namespace {
const QString drawingFilter = QStringLiteral("GraphType (*.gtype)");
}

void Studio::confirmClose(Step step, Completion done) {
    if (!isWindowModified()) {
        done(true);
        return;
    }
    const auto prompt = pending() ? tr("Apply the source changes and save the drawing?")
                                  : tr("Save changes to the drawing?");
    QMessageBox dialog(QMessageBox::Question, "GraphType", prompt, QMessageBox::NoButton, this);
    auto *store = dialog.addButton(tr("Save"), QMessageBox::AcceptRole);
    auto *discard = dialog.addButton(tr("Discard changes"), QMessageBox::DestructiveRole);
    dialog.addButton(tr("Cancel"), QMessageBox::RejectRole);
    dialog.setDefaultButton(store);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    dialog.exec();
    if (!step.current())
        return;
    if (dialog.clickedButton() == store)
        storeDrawing(savePath(false), path.isEmpty() ? SaveIntent::SaveAs : SaveIntent::Save, step, std::move(done), true);
    else
        done(dialog.clickedButton() == discard);
}

void Studio::closeEvent(QCloseEvent *event) {
    panel->cancelSliderDrag();
    if (closing || (!session.busy() && !isWindowModified())) {
        if (autosave)
            autosave->clear();
        return;
    }
    if (session.state() == Session::State::Offline) {
        if (!isWindowModified() ||
            QMessageBox::warning(this, "GraphType", tr("The engine is offline. Discard all unsaved changes and close?"),
                                 QMessageBox::Discard | QMessageBox::Cancel, QMessageBox::Cancel) == QMessageBox::Discard) {
            if (autosave)
                autosave->clear();
            return;
        }
    }
    event->ignore();
    if (closePending || session.state() != Session::State::Online)
        return;
    closePending = true;
    session.enqueue([this](Step step) {
        confirmClose(step, [step](bool ok) { step.finish(ok); });
    }, [this](bool ok) {
        closePending = false;
        if (ok) {
            closing = true;
            QMetaObject::invokeMethod(this, &QWidget::close, Qt::QueuedConnection);
        }
    });
}

void Studio::openExample(const QString &id) {
    if (id == "feuerbach" || id == "complete_quadrilateral" || id == "functions" || id == "curves" || id == "catenoid")
        return openFile(":/examples/" + id + ".gtype");
    QFile file(":/examples/" + id + ".txt");
    if (!file.open(QIODevice::ReadOnly)) {
        showNotice(tr("Could not open example %1. %2").arg(id, file.errorString()), true);
        return;
    }
    const auto bytes = file.readAll();
    if (file.error() != QFileDevice::NoError || !bytes.isValidUtf8() || bytes.isEmpty()) {
        showNotice(tr("Could not read example %1.").arg(id), true);
        return;
    }
    newDrawing(QString::fromUtf8(bytes));
}

void Studio::newDrawing(const QString &contents) {
    session.enqueue([this, contents](Step step) {
        confirmClose(step, [contents, step](bool ok) {
            if (!ok) {
                step.finish(false);
                return;
            }
            step.edit({{"op", "new"}, {"source", contents}});
        });
    });
}

void Studio::open() {
    openFile(QFileDialog::getOpenFileName(this, tr("Open drawing"), {}, drawingFilter));
}

void Studio::openFile(const QString &filename, Completion done) {
    session.enqueue([this, filename](Step step) {
        if (!nativeFile(filename)) {
            if (!filename.isEmpty())
                showNotice(tr("Choose a GraphType drawing ending in .gtype."), true);
            step.finish(false);
            return;
        }
        confirmClose(step, [this, filename, step](bool ok) {
            if (ok)
                loadDrawing(filename, step);
            else
                step.finish(false);
        });
    }, std::move(done));
}

void Studio::chooseAppendDrawing() {
    if (pending()) {
        showNotice(tr("Apply or revert the source changes first."), true);
        return;
    }
    appendFile(QFileDialog::getOpenFileName(this, tr("Append drawing"), {}, drawingFilter));
}

void Studio::appendFile(const QString &filename, Completion done) {
    session.enqueue([this, filename](Step step) { appendDrawing(filename, step); }, std::move(done));
}

void Studio::appendDrawing(const QString &filename, Step step) {
    if (!nativeFile(filename)) {
        if (!filename.isEmpty())
            showNotice(tr("Choose a GraphType drawing ending in .gtype."), true);
        step.finish(false);
        return;
    }
    // Never implicitly apply, discard or overwrite an unapplied source draft.
    if (pending()) {
        showNotice(tr("Apply or revert the source changes first."), true);
        step.finish(false);
        return;
    }
    QJsonObject inputs;
    const auto error = readObject(filename, inputs);
    if (!error.isEmpty()) {
        showNotice(tr("Could not append %1. %2").arg(QFileInfo(filename).fileName(), error), true, "native.append");
        step.finish(false);
        return;
    }
    step.request({{"op", "appendDocument"}, {"document", inputs}}, [this, step](const QJsonObject &reply) {
        if (!reply["ok"].toBool()) {
            step.finish(false);
            return;
        }
        QList<qint64> ids;
        for (const auto id : reply["pastedIds"].toArray())
            ids.append(id.toInteger());
        if (!ids.isEmpty()) {
            panel->selectMany(ids, ids.first());
            canvas->revealObjects(ids);
        }
        showSuccess(tr("Drawing appended. Undo once to remove the imported drawing."), "native.append");
        step.finish(true);
    });
}

QString Studio::readObject(const QString &filename, QJsonObject &result,
                           qint64 limit, DocumentIo::Stamp *stamp) {
    QByteArray bytes;
    const auto read = DocumentIo::readBytes(filename, limit, bytes, stamp);
    if (!read)
        return read.error;
    if (!bytes.isValidUtf8() || bytes.startsWith("\xef\xbb\xbf"))
        return tr("The drawing must use UTF-8 without a byte order mark.");
    QJsonParseError error;
    const auto doc = QJsonDocument::fromJson(bytes, &error);
    if (!doc.isObject())
        return error.error == QJsonParseError::NoError
            ? tr("The drawing must be a JSON object.")
            : tr("Could not read the drawing. %1").arg(error.errorString());
    result = doc.object();
    return {};
}

void Studio::loadDrawing(const QString &filename, Step step) {
    QJsonObject inputs;
    DocumentIo::Stamp stamp;
    const auto error = readObject(filename, inputs, DocumentIo::maxNativeBytes, &stamp);
    if (!error.isEmpty()) {
        session.logOperation("native.open_failed", "warning");
        showNotice(error, true);
        step.finish(false);
        return;
    }
    step.request({{"op", "open"}, {"document", inputs}}, [this, filename, stamp, step](const QJsonObject &reply) {
        const bool opened = reply["ok"].toBool();
        session.logOperation(opened ? "native.open_succeeded" : "native.open_failed",
                           opened ? "info" : "warning");
        if (opened && !filename.startsWith(":/")) {
            path = QFileInfo(filename).absoluteFilePath();
            diskStamp = stamp;
            updateControls();
        }
        step.finish(opened);
    });
}

QString Studio::savePath(bool copy) {
    if (!copy && !path.isEmpty())
        return path;
    const auto name = recoveredFrom ? QStringLiteral("recovered.gtype")
                                    : tr("Untitled") + QStringLiteral(".gtype");
    QFileDialog dialog(this, copy ? tr("Save drawing as") : tr("Save drawing"), {}, drawingFilter);
    dialog.setObjectName("nativeSaveDialog");
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
    dialog.setDefaultSuffix("gtype");
    dialog.selectFile(name);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    return dialog.exec() == QDialog::Accepted ? dialog.selectedFiles().first() : QString();
}

QString Studio::saveCode(SaveIntent intent) {
    switch (intent) {
    case SaveIntent::Save: return "native.save";
    case SaveIntent::SaveAs: return "native.save_as";
    case SaveIntent::ConfirmedCopy: return "native.snapshot";
    }
    Q_UNREACHABLE();
}

bool Studio::validDestination(const QString &filename, SaveIntent intent) {
    if (filename.isEmpty())
        return false;
    if (!nativeFile(filename)) {
        showNotice(tr("Choose a file name ending in .gtype."), true, saveCode(intent));
        return false;
    }
    if (recoveredFrom && !recoveredFrom->isEmpty() && DocumentIo::sameTarget(filename, *recoveredFrom)) {
        showNotice(tr("Choose a different file to keep the original drawing intact."), true, saveCode(intent));
        return false;
    }
    if (intent != SaveIntent::Save && !path.isEmpty() && DocumentIo::sameTarget(filename, path)) {
        showNotice(tr("Choose a different file to avoid overwriting the drawing."), true, saveCode(intent));
        return false;
    }
    return true;
}

void Studio::save(bool copy) {
    session.enqueue([this, copy](Step step) {
        const auto intent = copy || path.isEmpty() ? SaveIntent::SaveAs : SaveIntent::Save;
        storeDrawing(savePath(copy), intent, step, [step](bool ok) { step.finish(ok); }, true);
    });
}

void Studio::saveFile(const QString &filename, Completion done) {
    session.enqueue([this, filename](Step step) {
        const auto intent = !path.isEmpty() && DocumentIo::sameTarget(filename, path) ? SaveIntent::Save : SaveIntent::SaveAs;
        storeDrawing(filename, intent, step, [step](bool ok) { step.finish(ok); });
    }, std::move(done));
}

std::shared_ptr<DocumentIo::NativeWrite> Studio::prepareNativeWrite(const QString &filename, SaveIntent intent, bool interactive) {
    if (!validDestination(filename, intent))
        return {};
    auto transaction = std::make_shared<DocumentIo::NativeWrite>(filename);
    if (const auto result = transaction->prepare(); !result) {
        session.logOperation(result.failure == DocumentIo::Failure::Locked ? "native.save_locked"
                                                                         : "native.save_failed", "warning");
        showNotice(result.error, true, saveCode(intent));
        return {};
    }
    if (!path.isEmpty() && DocumentIo::sameTarget(filename, path)) {
        if (!diskStamp || !DocumentIo::sameStamp(transaction->before(), *diskStamp)) {
            session.logOperation("native.save_conflict", "warning");
            showNotice(tr("The drawing file changed on disk. Save as a different file or reopen the latest drawing."), true, saveCode(intent));
            return {};
        }
    } else if (transaction->before().exists) {
        if (!interactive) {
            session.logOperation("native.save_conflict", "warning");
            showNotice(tr("A file already exists at this destination. Choose a different file."), true, saveCode(intent));
            return {};
        }
        QMessageBox confirm(QMessageBox::Warning, "GraphType",
                            tr("A file already exists at this destination. Replace it?"),
                            QMessageBox::NoButton, this);
        confirm.setOption(QMessageBox::Option::DontUseNativeDialog);
        auto *replace = confirm.addButton(tr("Replace"), QMessageBox::DestructiveRole);
        confirm.setDefaultButton(confirm.addButton(tr("Cancel"), QMessageBox::RejectRole));
        connect(&session, &Session::interrupted, &confirm, &QDialog::reject);
        confirm.exec();
        if (confirm.clickedButton() != replace)
            return {};
    }
    return transaction;
}

bool Studio::commitNativeWrite(DocumentIo::NativeWrite &transaction, SaveIntent intent, const QByteArray &bytes,
                               DocumentIo::Stamp *written) {
    const auto result = transaction.commit(bytes, written);
    if (!result) {
        session.logOperation(result.failure == DocumentIo::Failure::Changed ? "native.save_conflict"
                                                                          : "native.save_failed", "warning");
        showNotice(result.failure == DocumentIo::Failure::Write
            ? tr("Could not save the file. %1").arg(result.error) : result.error, true, saveCode(intent));
        return false;
    }
    session.logOperation("native.save_succeeded");
    return true;
}

void Studio::saveSnapshot() {
    if (!idle() || document.isEmpty()) return;
    const auto intent = SaveIntent::ConfirmedCopy;
    QFileDialog dialog(this, tr("Save confirmed copy…"));
    dialog.setObjectName("snapshotSaveDialog");
    dialog.setOption(QFileDialog::DontUseNativeDialog);
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setNameFilter(drawingFilter);
    dialog.setDefaultSuffix("gtype");
    dialog.selectFile("recovered.gtype");
    if (dialog.exec() != QDialog::Accepted)
        return;
    const auto filename = dialog.selectedFiles().first();
    const auto transaction = prepareNativeWrite(filename, intent, true);
    if (transaction && commitNativeWrite(*transaction, intent, QJsonDocument(document).toJson(QJsonDocument::Compact)))
        showSuccess(tr("Saved the last confirmed drawing. Unapplied source changes are not included."), saveCode(intent), filename);
}

void Studio::storeDrawing(const QString &filename, SaveIntent intent, Step step, Completion done, bool interactive) {
    if (!step.current())
        return;
    const auto transaction = prepareNativeWrite(filename, intent, interactive);
    if (!transaction || !step.current()) {
        done(false);
        return;
    }
    auto store = [this, filename, intent, transaction, step, done](bool ok) {
        DocumentIo::Stamp written;
        if (!ok || !step.current() || !commitNativeWrite(*transaction, intent,
                QJsonDocument(document).toJson(QJsonDocument::Compact), &written)) {
            transaction->release();
            done(false);
            return;
        }
        if (intent == SaveIntent::SaveAs && feedback) feedback->resolve(saveCode(SaveIntent::Save));
        path = QFileInfo(filename).absoluteFilePath();
        diskStamp = written;
        recoveredFrom.reset();
        saved = document;
        transaction->release();
        updateControls();
        showSuccess(tr("Saved %1").arg(QFileInfo(filename).fileName()), saveCode(intent), filename);
        done(true);
    };
    if (pending())
        step.request({{"op", "apply"}, {"source", source->sourceText()}}, [store](const QJsonObject &reply) {
            store(reply["ok"].toBool());
        });
    else
        store(true);
}
