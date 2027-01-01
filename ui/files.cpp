#include "studio.h"
#include "diagnostics.h"
#include "canvas/canvas.h"
#include "print_preview.h"
#include "publication_destination.h"
#include "file_association.h"
#include "inspector.h"
#include "editor/source_editor.h"

#include <QCheckBox>
#include <QCloseEvent>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QDragEnterEvent>
#include <QDragMoveEvent>
#include <QDropEvent>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QSignalBlocker>
#include <QMessageBox>
#include <QMimeData>
#include <QTimer>
#include <QUrl>
#include <QPlainTextEdit>
#include <QPrinter>
#include <QPushButton>
#include <QSaveFile>
#include <QVBoxLayout>
#include <algorithm>
#include <cmath>

namespace {
const QString drawingFilter = QStringLiteral("GraphType (*.gtype)");

bool nativeFile(const QString &filename) {
    return filename.endsWith(".gtype", Qt::CaseInsensitive);
}

struct PublicationRegion {
    QRectF region;
    double width; // CSS pixels, natural export uses the region width.
};

std::optional<PublicationRegion> choosePublicationRegion(QWidget *parent, Canvas *canvas,
                                                         Session &session) {
    QDialog dialog(parent);
    dialog.setObjectName("publicationRegion");
    dialog.setWindowTitle(Studio::tr("Publication region"));
    auto *layout = new QVBoxLayout(&dialog);
    auto *hint = new QLabel(Studio::tr(
        "Choose the portion of the free canvas to publish. Cropping never changes the drawing."));
    hint->setWordWrap(true);
    layout->addWidget(hint);
    auto *form = new QFormLayout;
    layout->addLayout(form);

    const auto automatic = canvas->contentBounds();
    const auto viewport = canvas->visibleBounds();
    auto *mode = new QComboBox;
    mode->setObjectName("publicationRegionMode");
    mode->addItems({Studio::tr("Automatic (visible objects)"), Studio::tr("Current view"),
                    Studio::tr("Original paper (900 × 640)"), Studio::tr("Custom region")});
    form->addRow(Studio::tr("Region"), mode);

    auto number = [&](const QString &id, const QString &label, double min, double max) {
        auto *field = new QDoubleSpinBox;
        field->setObjectName(id);
        field->setDecimals(3);
        field->setRange(min, max);
        field->setKeyboardTracking(false);
        form->addRow(label, field);
        return field;
    };
    const auto left = number("regionLeft", Studio::tr("Left (canvas units)"), -1e12, 1e12);
    const auto top = number("regionTop", Studio::tr("Top (canvas units)"), -1e12, 1e12);
    const auto span = number("regionWidth", Studio::tr("Width (canvas units)"), 0.001, 1e12);
    const auto rise = number("regionHeight", Studio::tr("Height (canvas units)"), 0.001, 1e12);

    const double worldScale = canvas->worldScale();
    const auto publication = session.document()["publication"].toObject();
    const double fixedMm = publication["mmPerWorldUnit"].toDouble();
    auto *sizing = new QComboBox;
    sizing->setObjectName("publicationSizeMode");
    sizing->addItem(Studio::tr("Natural scale"), "natural");
    if (fixedMm > 0. && worldScale > 0.) {
        sizing->addItem(Studio::tr("Document scale (%1 mm per model unit)").arg(fixedMm, 0, 'g', 10), "document");
        sizing->setCurrentIndex(sizing->count() - 1);
    }
    sizing->addItem(Studio::tr("Specify physical width"), "width");
    sizing->addItem(Studio::tr("Specify physical height"), "height");
    form->addRow(Studio::tr("Sizing"), sizing);
    const auto width = number("publicationWidth", Studio::tr("Output width (mm)"), 0.067, 264583.333);
    const auto height = number("publicationHeight", Studio::tr("Output height (mm)"), 0.067, 264583.333);
    auto *dimensions = new QLabel;
    dimensions->setObjectName("publicationDimensions");
    dimensions->setWordWrap(true);
    form->addRow(dimensions);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    layout->addWidget(buttons);
    QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
    QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    QObject::connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    auto selected = [&] {
        switch (mode->currentIndex()) {
        case 0: return automatic;
        case 1: return viewport;
        case 2: return QRectF(0, 0, 900, 640);
        default: return QRectF(left->value(), top->value(), span->value(), rise->value());
        }
    };
    constexpr double mm = 25.4 / 96.;
    double outputWidth = 0.;
    auto updateSize = [&] {
        const auto region = selected();
        const auto method = sizing->currentData().toString();
        const bool explicitWidth = method == "width";
        const bool explicitHeight = method == "height";
        width->setEnabled(explicitWidth);
        height->setEnabled(explicitHeight);
        const auto resultWidth = explicitWidth ? width->value()
            : explicitHeight ? height->value() * region.width() / region.height()
            : method == "document" ? region.width() / worldScale * fixedMm
            : region.width() * mm;
        const auto resultHeight = resultWidth * region.height() / region.width();
        const bool valid = region.isValid() && std::isfinite(resultWidth) && std::isfinite(resultHeight)
            && resultWidth >= .25 * mm && resultHeight >= .25 * mm
            && resultWidth <= 1e6 * mm && resultHeight <= 1e6 * mm;
        {
            const QSignalBlocker blockWidth(width);
            const QSignalBlocker blockHeight(height);
            if (!explicitWidth)
                width->setValue(resultWidth);
            if (!explicitHeight)
                height->setValue(resultHeight);
        }
        // Explicit natural export must override any saved document scale.
        outputWidth = method == "natural" ? region.width() : resultWidth / mm;
        buttons->button(QDialogButtonBox::Ok)->setEnabled(valid);
        dimensions->setText(Studio::tr("Output: %1 × %2 mm (aspect ratio preserved)")
                  .arg(resultWidth, 0, 'f', 3).arg(resultHeight, 0, 'f', 3));
    };
    auto updateRegion = [&] {
        const bool custom = mode->currentIndex() == 3;
        if (!custom) {
            const auto region = selected();
            left->setValue(region.left());
            top->setValue(region.top());
            span->setValue(region.width());
            rise->setValue(region.height());
        }
        for (auto *field : {left, top, span, rise})
            field->setEnabled(custom);
        updateSize();
    };
    QObject::connect(mode, &QComboBox::currentIndexChanged, &dialog, updateRegion);
    QObject::connect(sizing, &QComboBox::currentIndexChanged, &dialog, updateSize);
    for (auto *field : {left, top, span, rise, width, height})
        QObject::connect(field, &QDoubleSpinBox::valueChanged, &dialog, updateSize);
    updateRegion();
    dialog.setMinimumWidth(400);
    if (dialog.exec() != QDialog::Accepted)
        return {};
    return PublicationRegion{selected(), outputWidth};
}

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
        storeDrawing(savePath(false), step, std::move(done), true);
    else
        done(dialog.clickedButton() == discard);
}

void Studio::closeEvent(QCloseEvent *event) {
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
    if (id == "feuerbach" || id == "complete_quadrilateral" || id == "functions")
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
        showNotice(tr("Could not append %1. %2").arg(QFileInfo(filename).fileName(), error), true);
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
        showNotice(tr("Drawing appended. Undo once to remove the imported drawing."));
        step.finish(true);
    });
}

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
        Diagnostics::event("native.open_failed", "warning");
        showNotice(error, true);
        step.finish(false);
        return;
    }
    step.request({{"op", "open"}, {"document", inputs}}, [this, filename, stamp, step](const QJsonObject &reply) {
        const bool opened = reply["ok"].toBool();
        Diagnostics::event(opened ? "native.open_succeeded" : "native.open_failed",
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
    QFileDialog dialog(this, tr("Save drawing"), {}, drawingFilter);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
    dialog.setDefaultSuffix("gtype");
    dialog.selectFile(name);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    return dialog.exec() == QDialog::Accepted ? dialog.selectedFiles().first() : QString();
}

bool Studio::validDestination(const QString &filename) {
    if (filename.isEmpty())
        return false;
    if (!nativeFile(filename)) {
        showNotice(tr("Choose a file name ending in .gtype."), true);
        return false;
    }
    if (recoveredFrom && !recoveredFrom->isEmpty() && DocumentIo::sameTarget(filename, *recoveredFrom)) {
        showNotice(tr("Choose a different file to keep the original drawing intact."), true);
        return false;
    }
    return true;
}

void Studio::save(bool copy) {
    session.enqueue([this, copy](Step step) {
        storeDrawing(savePath(copy), step, [step](bool ok) { step.finish(ok); }, true);
    });
}

void Studio::saveFile(const QString &filename, Completion done) {
    session.enqueue([this, filename](Step step) {
        storeDrawing(filename, step, [step](bool ok) { step.finish(ok); });
    }, std::move(done));
}

std::shared_ptr<DocumentIo::NativeWrite> Studio::prepareNativeWrite(const QString &filename, bool interactive) {
    if (!validDestination(filename))
        return {};
    auto transaction = std::make_shared<DocumentIo::NativeWrite>(filename);
    if (const auto result = transaction->prepare(); !result) {
        Diagnostics::event(result.failure == DocumentIo::Failure::Locked ? "native.save_locked"
                                                                         : "native.save_failed", "warning");
        showNotice(result.error, true);
        return {};
    }
    if (!path.isEmpty() && DocumentIo::sameTarget(filename, path)) {
        if (!diskStamp || !DocumentIo::sameStamp(transaction->before(), *diskStamp)) {
            Diagnostics::event("native.save_conflict", "warning");
            showNotice(tr("The drawing file changed on disk. Save as a different file or reopen the latest drawing."), true);
            return {};
        }
    } else if (transaction->before().exists) {
        if (!interactive) {
            Diagnostics::event("native.save_conflict", "warning");
            showNotice(tr("A file already exists at this destination. Choose a different file."), true);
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

bool Studio::commitNativeWrite(DocumentIo::NativeWrite &transaction, const QByteArray &bytes,
                               DocumentIo::Stamp *written) {
    const auto result = transaction.commit(bytes, written);
    if (!result) {
        Diagnostics::event(result.failure == DocumentIo::Failure::Changed ? "native.save_conflict"
                                                                          : "native.save_failed", "warning");
        showNotice(result.failure == DocumentIo::Failure::Write
            ? tr("Could not save the file. %1").arg(result.error) : result.error, true);
        return false;
    }
    Diagnostics::event("native.save_succeeded");
    return true;
}

void Studio::saveSnapshot() {
    QFileDialog dialog(this, tr("Save confirmed copy…"));
    dialog.setOption(QFileDialog::DontUseNativeDialog);
    dialog.setOption(QFileDialog::DontConfirmOverwrite);
    dialog.setAcceptMode(QFileDialog::AcceptSave);
    dialog.setNameFilter(drawingFilter);
    dialog.setDefaultSuffix("gtype");
    dialog.selectFile("recovered.gtype");
    if (dialog.exec() != QDialog::Accepted)
        return;
    const auto filename = dialog.selectedFiles().first();
    if (!validDestination(filename))
        return;
    if (!path.isEmpty() && DocumentIo::sameTarget(filename, path)) {
        showNotice(tr("Choose a different file to avoid overwriting the drawing."), true);
        return;
    }
    const auto transaction = prepareNativeWrite(filename, true);
    if (transaction && commitNativeWrite(*transaction, QJsonDocument(document).toJson(QJsonDocument::Compact)))
        showNotice(tr("Saved the last confirmed drawing. Unapplied source changes are not included."));
}

void Studio::storeDrawing(const QString &filename, Step step, Completion done, bool interactive) {
    if (!step.current())
        return;
    const auto transaction = prepareNativeWrite(filename, interactive);
    if (!transaction || !step.current()) {
        done(false);
        return;
    }
    auto store = [this, filename, transaction, step, done](bool ok) {
        DocumentIo::Stamp written;
        if (!ok || !step.current() || !commitNativeWrite(*transaction,
                QJsonDocument(document).toJson(QJsonDocument::Compact), &written)) {
            transaction->release();
            done(false);
            return;
        }
        path = QFileInfo(filename).absoluteFilePath();
        diskStamp = written;
        recoveredFrom.reset();
        saved = document;
        transaction->release();
        updateControls();
        done(true);
    };
    if (pending())
        step.request({{"op", "apply"}, {"source", source->sourceText()}}, [store](const QJsonObject &reply) {
            store(reply["ok"].toBool());
        });
    else
        store(true);
}

void Studio::printDrawing() {
    session.enqueue([this](Step step) {
        if (pending()) {
            step.finish(false);
            return;
        }
        if (!publicationError.isEmpty()) {
            showNotice(publicationError, true);
            step.finish(false);
            return;
        }
        const auto region = canvas->contentBounds();
        QPrinter printer(QPrinter::HighResolution);
        // A fresh Studio print operation must ask for its own destination;
        // do not inherit a PDF filename supplied by the platform print driver.
        printer.setOutputFileName({});
        printer.setPageOrientation(region.width() >= region.height()
            ? QPageLayout::Landscape : QPageLayout::Portrait);
        printer.setDocName(path.isEmpty() ? "GraphType" : QFileInfo(path).completeBaseName());
        const auto publication = session.document()["publication"].toObject();
        PrintPreview preview(this, *canvas, printer, region, 0.,
                             publication["mmPerWorldUnit"].toDouble(),
                             {path, recoveredFrom.value_or(QString())});
        connect(&session, &Session::interrupted, &preview, &QDialog::reject);
        const bool printed = preview.exec() == QDialog::Accepted && step.current();
        step.finish(printed);
    });
}

static QString extension(const QString &format) {
    if (format == "tikz")
        return "tex";
    return format == "pdf" || format == "emf" ? format : "svg";
}

void Studio::editPublicationScale() {
    QDialog dialog(this);
    dialog.setObjectName("documentScale");
    dialog.setWindowTitle(tr("Document scale"));
    auto *layout = new QVBoxLayout(&dialog);
    auto *hint = new QLabel(tr("Describe the model unit independently of the publication scale. Coordinates and measurement values are not converted."));
    hint->setWordWrap(true);
    layout->addWidget(hint);
    auto *form = new QFormLayout;
    layout->addLayout(form);
    const auto current = document["publication"].toObject();
    auto *unit = new QLineEdit(current["modelUnit"].toString());
    unit->setObjectName("modelUnit");
    unit->setPlaceholderText(tr("Optional, e.g. cm"));
    unit->setMaxLength(64);
    form->addRow(tr("Model unit"), unit);
    auto *fixed = new QCheckBox(tr("Use a fixed publication scale"));
    fixed->setObjectName("fixedPublicationScale");
    fixed->setChecked(current["mmPerWorldUnit"].isDouble());
    form->addRow(fixed);
    auto *mm = new QDoubleSpinBox;
    mm->setObjectName("mmPerWorldUnit");
    mm->setDecimals(9);
    mm->setRange(1e-9, 1e9);
    mm->setValue(current["mmPerWorldUnit"].toDouble(10.));
    mm->setEnabled(fixed->isChecked());
    form->addRow(tr("Millimeters per model unit"), mm);
    connect(fixed, &QCheckBox::toggled, mm, &QDoubleSpinBox::setEnabled);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    dialog.setMinimumWidth(420);
    if (dialog.exec() != QDialog::Accepted)
        return;
    QJsonObject publication;
    if (!unit->text().trimmed().isEmpty())
        publication["modelUnit"] = unit->text().trimmed();
    if (fixed->isChecked())
        publication["mmPerWorldUnit"] = mm->value();
    session.submit({{"op", "publicationScale"},
                    {"publication", publication.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(publication)}});
}

void Studio::exportDrawing() {
    if (!publicationError.isEmpty()) {
        showNotice(publicationError, true);
        return;
    }
    const auto selection = choosePublicationRegion(this, canvas, session);
    if (!selection)
        return;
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
        exportRegionFile(dialog.selectedFiles().first(), formats.at(filters.indexOf(dialog.selectedNameFilter())),
                         selection->region, selection->width);
}

void Studio::exportFile(const QString &filename, const QString &format, Completion done) {
    storeExportFile(filename, format, {}, std::move(done));
}

void Studio::exportRegionFile(const QString &filename, const QString &format,
                              const QRectF &region, double width, Completion done) {
    QJsonObject options{{"region", QJsonArray{region.left(), region.top(), region.right(), region.bottom()}}};
    if (width != 0.)
        options.insert("width", width);
    storeExportFile(filename, format, options, std::move(done));
}

void Studio::storeExportFile(const QString &filename, const QString &format,
                             const QJsonObject &options, Completion done) {
    session.enqueue([this, filename, format, options](Step step) {
        if (filename.isEmpty() || pending()) {
            step.finish(false);
            return;
        }
        const QString suffix = "." + extension(format);
        const QStringList protectedPaths{path, recoveredFrom.value_or(QString())};
        auto validate = [this, filename, suffix, protectedPaths](const std::optional<QString> &target = {}) {
            const auto result = target
                ? PublicationDestination::checkTarget(filename, suffix, protectedPaths, *target)
                : PublicationDestination::check(filename, suffix, protectedPaths);
            if (result == PublicationDestination::Result::Allowed)
                return true;
            Diagnostics::event("export.path_rejected", "warning");
            showNotice(PublicationDestination::message(result, suffix), true);
            return false;
        };
        if (!validate()) {
            step.finish(false);
            return;
        }
        if (format == "svg-embedded") {
            QMessageBox permission(QMessageBox::Question, tr("Embed fonts"), tr("Include the used glyphs in the SVG?"),
                                   QMessageBox::NoButton, this);
            permission.setObjectName("embedFontsConfirmation");
            permission.setOption(QMessageBox::Option::DontUseNativeDialog);
            permission.setInformativeText(tr("The SVG will contain a subset of the bundled font. Use outlines for readers that do not support embedded fonts."));
            auto *embed = permission.addButton(tr("Embed fonts"), QMessageBox::AcceptRole);
            permission.setDefaultButton(permission.addButton(tr("Cancel"), QMessageBox::RejectRole));
            connect(&session, &Session::interrupted, &permission, &QDialog::reject);
            permission.exec();
            if (permission.clickedButton() != embed) {
                step.finish(false);
                return;
            }
        }
        QJsonObject command = options;
        command.insert("op", "export");
        command.insert("format", format);
        step.request(command, [this, filename, format, validate, step](const QJsonObject &output) {
            if (!output["ok"].toBool()) {
                Diagnostics::event("export.failed", "error");
                step.finish(false);
                return;
            }
            const bool binary = format == "pdf" || format == "emf";
            const auto bytes = binary
                ? QByteArray::fromBase64(output["base64"].toString().toLatin1(), QByteArray::AbortOnBase64DecodingErrors)
                : output[format == "tikz" ? "tikz" : "svg"].toString().toUtf8();
            if (bytes.isEmpty()) {
                Diagnostics::event("export.failed", "error");
                showNotice(tr("The drawing engine returned an empty file."), true);
                step.finish(false);
                return;
            }
            // Revalidate after the asynchronous engine reply, and again just
            // before the atomic replacement. Never enable direct-write fallback.
            const auto target = DocumentIo::canonicalTarget(filename);
            if (!validate(target)) {
                step.finish(false);
                return;
            }
            QSaveFile file(target);
            file.setDirectWriteFallback(false);
            if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size()) {
                Diagnostics::event("export.failed", "error");
                showNotice(tr("Could not save the file. %1").arg(file.errorString()), true);
                step.finish(false);
                return;
            }
            if (!validate(target)) {
                file.cancelWriting();
                step.finish(false);
                return;
            }
            const bool ok = file.commit();
            Diagnostics::event(ok ? "export.succeeded" : "export.failed", ok ? "info" : "error");
            if (ok)
                showNotice(tr("Exported %1").arg(filename));
            else
                showNotice(tr("Could not save the file. %1").arg(file.errorString()), true);
            step.finish(ok);
        });
    }, std::move(done));
}
