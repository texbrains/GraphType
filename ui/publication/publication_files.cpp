#include "studio.h"
#include "diagnostics.h"
#include "canvas/canvas.h"
#include "print_preview.h"
#include "publication_destination.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QMessageBox>
#include <QPrinter>
#include <QPushButton>
#include <QSaveFile>
#include <QSignalBlocker>
#include <QVBoxLayout>

#include <algorithm>
#include <cmath>
#include <memory>
#include <utility>

namespace {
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

void Studio::showPublicationBlock() {
    showStatus(publicationError, true);
    if (feedback) {
        feedback->post({Feedback::Level::Error, "publication.blocked", publicationError, 0, 0,
                        session.revision(), session.requestId()});
        feedback->revealDrawingIssues();
    }
}

void Studio::printDrawing() {
    session.enqueue([this](Step step) {
        if (pending()) {
            step.finish(false);
            return;
        }
        if (!publicationError.isEmpty()) {
            showPublicationBlock();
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
        struct NativePrintState {
            bool inFlight = false;
            bool dialogClosed = false;
        };
        auto state = std::make_shared<NativePrintState>();
        PrintPreview::PdfRequest requestPdf = [step, state](const QJsonObject &command, PrintPreview::PdfReply done) {
            if (!step.current())
                return;
            state->inFlight = true;
            step.request(command, [step, state, done = std::move(done)](const QJsonObject &reply) {
                state->inFlight = false;
                if (state->dialogClosed) {
                    // The modal preview can be cancelled while generating PDF.
                    // Consume that reply before dispatching the next queued job.
                    step.finish(false);
                    return;
                }
                done(reply);
            });
        };
        PrintPreview preview(this, *canvas, printer, region, 0.,
                             publication["mmPerWorldUnit"].toDouble(),
                             {path, recoveredFrom.value_or(QString())}, std::move(requestPdf));
        connect(&session, &Session::interrupted, &preview, &QDialog::reject);
        const bool printed = preview.exec() == QDialog::Accepted && step.current();
        state->dialogClosed = true;
        if (printed) {
            if (!printer.outputFileName().isEmpty() && printer.outputFormat() == QPrinter::PdfFormat)
                showSuccess(tr("Saved PDF %1").arg(QFileInfo(printer.outputFileName()).fileName()),
                            "publication.print", printer.outputFileName());
            else
                showSuccess(tr("Print job submitted."), "publication.print");
        }
        if (!state->inFlight)
            step.finish(printed);
    });
}

static QString extension(const QString &format) {
    if (format == "tikz")
        return "tex";
    return format == "pdf" || format == "emf" ? format : "svg";
}

void Studio::editMathFont() {
    QDialog dialog(this);
    dialog.setObjectName("documentMathFont");
    dialog.setWindowTitle(tr("Math font"));
    auto *layout = new QVBoxLayout(&dialog);
    auto *hint = new QLabel(tr("Changes formulas, point labels, and mathematical tick labels in this drawing. Ordinary text keeps its current font."));
    hint->setWordWrap(true);
    layout->addWidget(hint);
    auto *form = new QFormLayout;
    auto *font = new QComboBox;
    font->setObjectName("mathFontPreset");
    font->addItem(tr("Computer Modern (default)"), "computerModern");
    font->addItem(tr("Times (newtx)"), "times");
    font->setCurrentIndex(document["mathFont"].toString() == "times" ? 1 : 0);
    form->addRow(tr("Math font"), font);
    layout->addLayout(form);
    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    layout->addWidget(buttons);
    connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
    connect(&session, &Session::interrupted, &dialog, &QDialog::reject);
    dialog.setMinimumWidth(420);
    if (dialog.exec() == QDialog::Accepted)
        session.submit({{"op", "mathFont"}, {"font", font->currentData().toString()}});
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
        showPublicationBlock();
        return;
    }
    const auto selection = choosePublicationRegion(this, canvas, session);
    if (!selection)
        return;
    const QStringList filters{tr("SVG with outlined text (*.svg)"), tr("SVG with editable text (*.svg)"),
                              tr("SVG with embedded font subsets (*.svg)"), tr("TikZ source (*.tex)"),
                              tr("PDF with searchable text (*.pdf)"), tr("Enhanced Metafile (*.emf)")};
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
            session.logOperation("export.path_rejected", "warning");
            showNotice(PublicationDestination::message(result, suffix), true, "publication.export");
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
                session.logOperation("export.failed", "error");
                step.finish(false);
                return;
            }
            const bool binary = format == "pdf" || format == "emf";
            const auto bytes = binary
                ? QByteArray::fromBase64(output["base64"].toString().toLatin1(), QByteArray::AbortOnBase64DecodingErrors)
                : output[format == "tikz" ? "tikz" : "svg"].toString().toUtf8();
            if (bytes.isEmpty()) {
                session.logOperation("export.failed", "error");
                showNotice(tr("The drawing engine returned an empty file."), true, "publication.export");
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
                session.logOperation("export.failed", "error");
                showNotice(tr("Could not save the file. %1").arg(file.errorString()), true, "publication.export");
                step.finish(false);
                return;
            }
            if (!validate(target)) {
                file.cancelWriting();
                step.finish(false);
                return;
            }
            const bool ok = file.commit();
            session.logOperation(ok ? "export.succeeded" : "export.failed", ok ? "info" : "error");
            if (ok)
                showSuccess(tr("Exported %1").arg(filename), "publication.export", filename);
            else
                showNotice(tr("Could not save the file. %1").arg(file.errorString()), true, "publication.export");
            step.finish(ok);
        });
    }, std::move(done));
}
