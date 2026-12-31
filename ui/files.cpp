#include "studio.h"
#include "canvas/canvas.h"

#include <QCloseEvent>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QJsonDocument>
#include <QMessageBox>
#include <QPlainTextEdit>
#include <QPrintDialog>
#include <QPrinter>
#include <QPushButton>
#include <QSaveFile>

void Studio::confirmClose(Completion done) {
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
    dialog.exec();
    if (dialog.clickedButton() == store)
        storeDrawing(savePath(false), std::move(done));
    else
        done(dialog.clickedButton() == discard);
}

void Studio::closeEvent(QCloseEvent *event) {
    if (closing || (idle() && !dragging && !isWindowModified()))
        return;
    event->ignore();
    if (closePending)
        return;
    closePending = true;
    enqueue([this](Completion finish) { confirmClose(finish); }, [this](bool ok) {
        closePending = false;
        if (ok) {
            closing = true;
            QMetaObject::invokeMethod(this, &QWidget::close, Qt::QueuedConnection);
        }
    });
}

void Studio::openExample(const QString &id) {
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
    enqueue([this, contents](Completion finish) {
        confirmClose([this, contents, finish](bool ok) {
            if (!ok) {
                finish(false);
                return;
            }
            edit({{"op", "new"}, {"source", contents}}, finish);
        });
    }, [this](bool ok) {
        if (ok) {
            path.clear();
            saved = document;
            updateControls();
        }
    });
}

void Studio::open() {
    openFile(QFileDialog::getOpenFileName(this, tr("Open drawing"), {}, "GraphType (*.json)"));
}

void Studio::openFile(const QString &filename, Completion done) {
    enqueue([this, filename](Completion finish) {
        if (filename.isEmpty()) {
            finish(false);
            return;
        }
        confirmClose([this, filename, finish](bool ok) {
            if (ok)
                loadDrawing(filename, finish);
            else
                finish(false);
        });
    }, std::move(done));
}

void Studio::loadDrawing(const QString &filename, Completion done) {
    QFile file(filename);
    auto fail = [this, &done](const QString &message) {
        showNotice(message, true);
        done(false);
    };
    if (!file.open(QIODevice::ReadOnly))
        return fail(file.errorString());
    const QByteArray bytes = file.readAll();
    if (file.error() != QFileDevice::NoError)
        return fail(file.errorString());
    if (!bytes.isValidUtf8())
        return fail(tr("The drawing must use UTF-8 encoding."));
    QJsonParseError error;
    const auto doc = QJsonDocument::fromJson(bytes, &error);
    if (!doc.isObject())
        return fail(error.error == QJsonParseError::NoError
                        ? tr("The drawing must be a JSON object.")
                        : tr("Could not read the drawing. %1").arg(error.errorString()));
    edit({{"op", "open"}, {"document", doc.object()}}, [this, filename, done](bool opened) {
        if (opened) {
            path = filename;
            saved = document;
            updateControls();
        }
        done(opened);
    });
}

bool Studio::write(const QString &filename, const QByteArray &bytes) {
    QSaveFile file(filename);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
        showNotice(tr("Could not save the file. %1").arg(file.errorString()), true);
        return false;
    }
    return true;
}

QString Studio::savePath(bool copy) {
    if (!copy && !path.isEmpty())
        return path;
    return QFileDialog::getSaveFileName(this, tr("Save drawing"), "figure.json", "GraphType (*.json)");
}

void Studio::save(bool copy) {
    enqueue([this, copy](Completion finish) { storeDrawing(savePath(copy), finish); });
}

void Studio::saveFile(const QString &filename, Completion done) {
    enqueue([this, filename](Completion finish) { storeDrawing(filename, finish); }, std::move(done));
}

void Studio::storeDrawing(const QString &filename, Completion done) {
    if (filename.isEmpty()) {
        done(false);
        return;
    }
    auto store = [this, filename, done](bool ok) {
        if (!ok || !write(filename, QJsonDocument(document).toJson())) {
            done(false);
            return;
        }
        path = filename;
        saved = document;
        updateControls();
        done(true);
    };
    if (pending())
        edit({{"op", "apply"}, {"source", source->toPlainText()}}, store);
    else
        store(true);
}

void Studio::printDrawing() {
    enqueue([this](Completion finish) {
        if (pending()) {
            finish(false);
            return;
        }
        QPrinter printer(QPrinter::HighResolution);
        printer.setPageOrientation(QPageLayout::Landscape);
        printer.setDocName(path.isEmpty() ? "GraphType" : QFileInfo(path).completeBaseName());
        QPrintDialog dialog(&printer, this);
        dialog.setMinMax(1, 1);
        if (dialog.exec() != QDialog::Accepted) {
            finish(false);
            return;
        }
        const bool ok = canvas->printPage(printer);
        if (!ok)
            showNotice(tr("Could not print the drawing. Check the printer and try again."), true);
        finish(ok);
    });
}

static QString extension(const QString &format) {
    if (format == "tikz")
        return "tex";
    return format == "pdf" || format == "emf" ? format : "svg";
}

void Studio::exportDrawing() {
    const QStringList filters{tr("SVG with outlined text (*.svg)"), tr("SVG with editable text (*.svg)"),
                              tr("SVG with embedded font subsets (*.svg)"), tr("TikZ source (*.tex)"),
                              tr("PDF document (*.pdf)"), tr("Enhanced Metafile (*.emf)")};
    const QStringList formats{"svg", "svg-text", "svg-embedded", "tikz", "pdf", "emf"};
    QFileDialog dialog(this, tr("Export drawing"));
    // Keep the three SVG choices distinct on platforms that group filters by extension.
    dialog.setOption(QFileDialog::DontUseNativeDialog);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setNameFilters(filters);
    dialog.setDefaultSuffix("svg");
    dialog.selectFile("figure");
    connect(&dialog, &QFileDialog::filterSelected, &dialog, [&](const QString &filter) {
        dialog.setDefaultSuffix(extension(formats.at(filters.indexOf(filter))));
    });
    if (dialog.exec() == QDialog::Accepted)
        exportFile(dialog.selectedFiles().first(), formats.at(filters.indexOf(dialog.selectedNameFilter())));
}

void Studio::exportFile(const QString &filename, const QString &format, Completion done) {
    enqueue([this, filename, format](Completion finish) {
        if (filename.isEmpty() || pending()) {
            finish(false);
            return;
        }
        if (!path.isEmpty() && QFileInfo(filename) == QFileInfo(path)) {
            showNotice(tr("Choose a different file to avoid overwriting the drawing."), true);
            finish(false);
            return;
        }
        const QString suffix = "." + extension(format);
        if (!filename.endsWith(suffix, Qt::CaseInsensitive)) {
            showNotice(tr("Choose a file name ending in %1.").arg(suffix), true);
            finish(false);
            return;
        }
        if (format == "svg-embedded") {
            QMessageBox permission(QMessageBox::Question, tr("Embed fonts"), tr("Include the used glyphs in the SVG?"),
                                   QMessageBox::NoButton, this);
            permission.setInformativeText(tr("The SVG will contain a subset of the bundled font. Use outlines for readers that do not support embedded fonts."));
            auto *embed = permission.addButton(tr("Embed fonts"), QMessageBox::AcceptRole);
            permission.setDefaultButton(permission.addButton(tr("Cancel"), QMessageBox::RejectRole));
            permission.exec();
            if (permission.clickedButton() != embed) {
                finish(false);
                return;
            }
        }
        session.request({{"op", "export"}, {"format", format}}, [this, filename, format, finish](const QJsonObject &output) {
            if (!output["ok"].toBool()) {
                showNotice(output["error"].toString(), true);
                finish(false);
                return;
            }
            const bool binary = format == "pdf" || format == "emf";
            const auto bytes = binary
                ? QByteArray::fromBase64(output["base64"].toString().toLatin1(), QByteArray::AbortOnBase64DecodingErrors)
                : output[format == "tikz" ? "tikz" : "svg"].toString().toUtf8();
            if (bytes.isEmpty()) {
                showNotice(tr("The drawing engine returned an empty file."), true);
                finish(false);
                return;
            }
            const bool ok = write(filename, bytes);
            if (ok)
                showNotice(tr("Exported %1").arg(filename));
            finish(ok);
        });
    }, std::move(done));
}
