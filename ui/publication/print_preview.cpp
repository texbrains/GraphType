#include "print_preview.h"
#include "canvas/canvas.h"
#include "publication_destination.h"
#include "diagnostics.h"

#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QLocale>
#include <QPageLayout>
#include <QPrintPreviewWidget>
#include <QPrinterInfo>
#include <QPushButton>
#include <QSaveFile>
#include <QScopedValueRollback>
#include <QScrollArea>
#include <QSpinBox>
#include <QTemporaryFile>
#include <QVBoxLayout>

#include <algorithm>
#include <cmath>
#include <utility>

namespace {
constexpr double millimetersPerCssPixel = 25.4 / 96.;

QDoubleSpinBox *number(const QString &id, double min, double max, int decimals = 2) {
    auto *field = new QDoubleSpinBox;
    field->setObjectName(id);
    field->setRange(min, max);
    field->setDecimals(decimals);
    field->setKeyboardTracking(false);
    field->setSingleStep(1.);
    return field;
}
}

PrintPreview::PrintPreview(QWidget *parent, const Canvas &canvas, QPrinter &printer,
                           QRectF requestedRegion, double requestedWidth, double documentMm,
                           QStringList protectedPaths)
    : QDialog(parent), canvas(canvas), printer(printer), automaticRegion(requestedRegion),
      viewportRegion(canvas.visibleBounds()), region(requestedRegion), mmPerWorldUnit(documentMm),
      protectedNativePaths(std::move(protectedPaths)) {
    setObjectName("printPreviewDialog");
    setWindowTitle(tr("Print preview"));
    resize(1120, 800);
    auto *layout = new QVBoxLayout(this);
    auto *body = new QHBoxLayout;
    preview = new QPrintPreviewWidget(&printer, this);
    preview->setObjectName("printPreview");
    auto previewPolicy = preview->sizePolicy();
    previewPolicy.setRetainSizeWhenHidden(true);
    preview->setSizePolicy(previewPolicy);
    body->addWidget(preview, 1);

    auto *scroll = new QScrollArea;
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    scroll->setMinimumWidth(330);
    scroll->setMaximumWidth(420);
    auto *panel = new QWidget;
    auto *controls = new QVBoxLayout(panel);
    controls->setContentsMargins(8, 0, 8, 0);
    scroll->setWidget(panel);
    body->addWidget(scroll);
    auto group = [&](const QString &title) {
        auto *box = new QGroupBox(title);
        auto *form = new QFormLayout(box);
        form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
        controls->addWidget(box);
        return form;
    };

    auto *device = group(tr("Printer"));
    destination = new QComboBox;
    destination->setObjectName("printDestination");
    destination->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    destination->setMinimumContentsLength(16);
    for (const auto &name : QPrinterInfo::availablePrinterNames())
        destination->addItem(name, name);
    destination->addItem(tr("Save as PDF (outlined text)"), QString());
    const int nativeIndex = destination->findData(printer.printerName());
    destination->setCurrentIndex(printer.outputFormat() == QPrinter::PdfFormat || nativeIndex < 0
        ? destination->count() - 1 : nativeIndex);
    device->addRow(tr("Destination"), destination);
    copies = new QSpinBox;
    copies->setObjectName("printCopies");
    copies->setRange(1, 999);
    copies->setValue(1);
    device->addRow(tr("Copies"), copies);

    auto *pageForm = group(tr("Page setup"));
    paper = new QComboBox;
    paper->setObjectName("printPaper");
    pageForm->addRow(tr("Paper"), paper);
    orientation = new QComboBox;
    orientation->setObjectName("printOrientation");
    orientation->addItems({tr("Portrait"), tr("Landscape")});
    pageForm->addRow(tr("Orientation"), orientation);
    const QStringList marginLabels{tr("Left margin (mm)"), tr("Top margin (mm)"),
                                   tr("Right margin (mm)"), tr("Bottom margin (mm)")};
    const QStringList marginIds{"printLeft", "printTop", "printRight", "printBottom"};
    for (size_t i = 0; i < margins.size(); ++i) {
        margins[i] = number(marginIds.at(qsizetype(i)), 0, 1000, 3);
        pageForm->addRow(marginLabels.at(qsizetype(i)), margins[i]);
    }

    auto *drawing = group(tr("Drawing layout"));
    regionMode = new QComboBox;
    regionMode->setObjectName("printRegionMode");
    regionMode->addItems({tr("Automatic (visible objects)"), tr("Current view"),
                          tr("Original paper (900 × 640)"), tr("Custom region")});
    drawing->addRow(tr("Region"), regionMode);
    customRegion = new QWidget;
    auto *cropForm = new QFormLayout(customRegion);
    cropForm->setContentsMargins(0, 0, 0, 0);
    const QStringList cropLabels{tr("Left (canvas units)"), tr("Top (canvas units)"),
                                 tr("Width (canvas units)"), tr("Height (canvas units)")};
    const QStringList cropIds{"printRegionLeft", "printRegionTop", "printRegionWidth", "printRegionHeight"};
    for (size_t i = 0; i < regionFields.size(); ++i) {
        regionFields[i] = number(cropIds.at(qsizetype(i)), i < 2 ? -1e12 : .001, 1e12, 3);
        cropForm->addRow(cropLabels.at(qsizetype(i)), regionFields[i]);
    }
    drawing->addRow(customRegion);
    scale = new QComboBox;
    scale->setObjectName("printScale");
    scale->addItem(tr("Fit to printable area"), "fit");
    scale->addItem(tr("Physical width"), "width");
    scale->addItem(tr("Physical height"), "height");
    if (mmPerWorldUnit > 0. && canvas.worldScale() > 0.)
        scale->addItem(tr("Document scale (%1 mm per model unit)").arg(mmPerWorldUnit, 0, 'g', 10), "document");
    scale->setCurrentIndex(requestedWidth > 0 ? 1 : scale->findData("document") >= 0
        ? scale->findData("document") : 0);
    drawing->addRow(tr("Scale"), scale);
    width = number("printWidth", .01, 264583.333, 3);
    height = number("printHeight", .01, 264583.333, 3);
    physicalWidth = requestedWidth > 0 ? requestedWidth : region.width();
    physicalHeight = physicalWidth * region.height() / region.width();
    width->setValue(physicalWidth * millimetersPerCssPixel);
    height->setValue(physicalHeight * millimetersPerCssPixel);
    drawing->addRow(tr("Width (mm)"), width);
    drawing->addRow(tr("Height (mm)"), height);

    status = new QLabel;
    status->setObjectName("printStatus");
    status->setWordWrap(true);
    controls->addWidget(status);
    controls->addStretch();
    layout->addLayout(body, 1);

    auto *buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
    auto *fit = buttons->addButton(tr("Fit preview"), QDialogButtonBox::ActionRole);
    auto *minus = buttons->addButton(tr("Zoom out"), QDialogButtonBox::ActionRole);
    auto *plus = buttons->addButton(tr("Zoom in"), QDialogButtonBox::ActionRole);
    printButton = buttons->addButton(tr("Print"), QDialogButtonBox::AcceptRole);
    printButton->setObjectName("previewPrint");
    // Enter in an editing field must not unexpectedly send a job.
    printButton->setAutoDefault(false);
    printButton->setDefault(false);
    for (auto *button : buttons->buttons())
        if (auto *push = qobject_cast<QPushButton *>(button))
            push->setAutoDefault(false);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(fit, &QPushButton::clicked, preview, &QPrintPreviewWidget::fitInView);
    connect(minus, &QPushButton::clicked, this, [this] { preview->zoomOut(); });
    connect(plus, &QPushButton::clicked, this, [this] { preview->zoomIn(); });
    connect(printButton, &QPushButton::clicked, this, &PrintPreview::print);
    layout->addWidget(buttons);

    connect(preview, &QPrintPreviewWidget::paintRequested, this, [this](QPrinter *target) {
        previewValid = layoutValid && destinationValid() && fits(*target, region, drawingWidth())
            && this->canvas.printPage(*target, region, drawingWidth());
    });
    if (pdfDestination() && printer.outputFormat() != QPrinter::PdfFormat) {
        printer.setOutputFileName({});
        printer.setOutputFormat(QPrinter::PdfFormat);
    }
    loadDeviceCapabilities();
    syncLayout();
    for (auto *field : margins)
        connect(field, &QDoubleSpinBox::valueChanged, this, &PrintPreview::changeLayout);
    connect(paper, &QComboBox::currentIndexChanged, this, &PrintPreview::changeLayout);
    connect(orientation, &QComboBox::currentIndexChanged, this, &PrintPreview::changeLayout);
    connect(destination, &QComboBox::currentIndexChanged, this, &PrintPreview::changeDestination);
    connect(regionMode, &QComboBox::currentIndexChanged, this, &PrintPreview::changeRegion);
    for (auto *field : regionFields)
        connect(field, &QDoubleSpinBox::valueChanged, this, &PrintPreview::changeRegion);
    connect(scale, &QComboBox::currentIndexChanged, this, &PrintPreview::refresh);
    connect(width, &QDoubleSpinBox::valueChanged, this, [this](double mm) {
        if (!synchronizing && scale->currentData() == "width") {
            physicalWidth = mm / millimetersPerCssPixel;
            refresh();
        }
    });
    connect(height, &QDoubleSpinBox::valueChanged, this, [this](double mm) {
        if (!synchronizing && scale->currentData() == "height") {
            physicalHeight = mm / millimetersPerCssPixel;
            refresh();
        }
    });
    changeRegion();
}

bool PrintPreview::pdfDestination() const {
    return destination->currentData().toString().isEmpty();
}

bool PrintPreview::destinationValid() const {
    return printer.isValid() && (pdfDestination() ? printer.outputFormat() == QPrinter::PdfFormat
        : printer.outputFormat() == QPrinter::NativeFormat
            && printer.printerName() == destination->currentData().toString());
}

void PrintPreview::loadDeviceCapabilities() {
    QScopedValueRollback guard(synchronizing, true);
    pageSizes.clear();
    paper->clear();
    if (!pdfDestination())
        pageSizes = QPrinterInfo(printer).supportedPageSizes();
    if (pageSizes.isEmpty())
        for (const auto id : {QPageSize::A4, QPageSize::A3, QPageSize::A5, QPageSize::Letter, QPageSize::Legal})
            pageSizes.append(QPageSize(id));
    for (const auto &size : pageSizes)
        paper->addItem(size.name());
    copies->setEnabled(!pdfDestination() && destinationValid() && printer.supportsMultipleCopies());
    if (!copies->isEnabled())
        copies->setValue(1);
    copies->setToolTip(copies->isEnabled() ? QString() : tr("This destination supports one copy per job."));
    printer.setCopyCount(1);
    printButton->setText(pdfDestination() ? tr("Save PDF…") : tr("Print"));
}

void PrintPreview::changeDestination() {
    if (synchronizing)
        return;
    const auto previous = printer.pageLayout();
    const auto docName = printer.docName();
    printer.setOutputFileName({});
    if (pdfDestination()) {
        printer.setOutputFormat(QPrinter::PdfFormat);
    } else {
        printer.setOutputFormat(QPrinter::NativeFormat);
        printer.setPrinterName(destination->currentData().toString());
    }
    printer.setDocName(docName);
    printer.setFullPage(false);
    loadDeviceCapabilities();
    if (destinationValid()) {
        // Keep the user's paper and orientation when supported. Driver minimum
        // margins take precedence; the actual geometry is always shown again.
        const auto supported = std::find_if(pageSizes.cbegin(), pageSizes.cend(),
            [&](const QPageSize &s) { return s.isEquivalentTo(previous.pageSize()); });
        if (supported != pageSizes.cend())
            printer.setPageSize(*supported);
        printer.setPageOrientation(previous.orientation());
        auto page = printer.pageLayout();
        page.setUnits(QPageLayout::Millimeter);
        page.setMargins(previous.margins(QPageLayout::Millimeter), QPageLayout::OutOfBoundsPolicy::Clamp);
        printer.setPageLayout(page);
    }
    layoutValid = destinationValid();
    syncLayout();
    refresh();
}

void PrintPreview::changeRegion() {
    if (synchronizing)
        return;
    {
        QScopedValueRollback guard(synchronizing, true);
        switch (regionMode->currentIndex()) {
        case 0: region = automaticRegion; break;
        case 1: region = viewportRegion; break;
        case 2: region = QRectF(0, 0, 900, 640); break;
        default:
            region = QRectF(regionFields[0]->value(), regionFields[1]->value(),
                            regionFields[2]->value(), regionFields[3]->value());
            break;
        }
        const bool custom = regionMode->currentIndex() == 3;
        customRegion->setVisible(custom);
        if (!custom) {
            const std::array values{region.left(), region.top(), region.width(), region.height()};
            for (size_t i = 0; i < regionFields.size(); ++i)
                regionFields[i]->setValue(values[i]);
        }
    }
    refresh();
}

double PrintPreview::drawingWidth() const {
    const auto mode = scale->currentData().toString();
    if (mode == "width")
        return physicalWidth;
    if (mode == "height")
        return physicalHeight * region.width() / region.height();
    if (mode == "document")
        return region.width() / canvas.worldScale() * mmPerWorldUnit / millimetersPerCssPixel;
    return 0.;
}

bool PrintPreview::fits(const QPrinter &printer, QRectF region, double width) {
    const auto page = printer.pageRect(QPrinter::DevicePixel);
    if (!region.isValid() || !page.isValid() || !std::isfinite(width) || width < 0.)
        return false;
    const double maximum = std::min(page.width() / region.width(), page.height() / region.height());
    const double fit = width > 0 ? width / region.width() * printer.resolution() / 96. : maximum;
    return std::isfinite(fit) && fit > 0. && fit <= maximum + 1e-8;
}

bool PrintPreview::canPrint() const {
    return destinationValid() && layoutValid && previewValid && fits(printer, region, drawingWidth());
}

void PrintPreview::syncLayout() {
    QScopedValueRollback guard(synchronizing, true);
    auto page = printer.pageLayout();
    page.setUnits(QPageLayout::Millimeter);
    int index = int(pageSizes.indexOf(page.pageSize()));
    if (index < 0) {
        index = int(pageSizes.size());
        pageSizes.append(page.pageSize());
        paper->addItem(page.pageSize().name());
    }
    paper->setCurrentIndex(index);
    orientation->setCurrentIndex(page.orientation() == QPageLayout::Landscape ? 1 : 0);
    const auto m = page.margins();
    const std::array values{m.left(), m.top(), m.right(), m.bottom()};
    for (size_t i = 0; i < margins.size(); ++i)
        margins[i]->setValue(values[i]);
}

void PrintPreview::changeLayout() {
    if (synchronizing || !destinationValid() || paper->currentIndex() < 0)
        return;
    // Query the driver for the new paper/orientation's real minimum margins
    // before validating requested margins. Do not carry old device bounds.
    const auto requestedPaper = pageSizes.at(paper->currentIndex());
    const auto requestedOrientation = orientation->currentIndex() == 1 ? QPageLayout::Landscape : QPageLayout::Portrait;
    const bool changedPaper = requestedPaper != printer.pageLayout().pageSize()
        || requestedOrientation != printer.pageLayout().orientation();
    if (changedPaper) {
        if (!printer.setPageSize(requestedPaper) || !printer.setPageOrientation(requestedOrientation)) {
            layoutValid = false;
            refresh();
            return;
        }
    }
    auto page = printer.pageLayout();
    page.setUnits(QPageLayout::Millimeter);
    layoutValid = page.setMargins(QMarginsF(margins[0]->value(), margins[1]->value(),
                                          margins[2]->value(), margins[3]->value()), changedPaper
            ? QPageLayout::OutOfBoundsPolicy::Clamp : QPageLayout::OutOfBoundsPolicy::Reject)
        && printer.setPageLayout(page);
    if (layoutValid)
        syncLayout();
    refresh();
}

void PrintPreview::refresh() {
    const auto mode = scale->currentData().toString();
    width->setEnabled(mode == "width");
    height->setEnabled(mode == "height");
    const auto page = printer.pageRect(QPrinter::Millimeter);
    const double fitWidth = std::min(page.width(), page.height() * region.width() / region.height());
    const double mmWidth = drawingWidth() > 0 ? drawingWidth() * millimetersPerCssPixel : fitWidth;
    const double mmHeight = mmWidth * region.height() / region.width();
    {
        QScopedValueRollback guard(synchronizing, true);
        width->setValue(mmWidth);
        height->setValue(mmHeight);
    }
    previewValid = false;
    const bool fitsPage = destinationValid() && layoutValid && fits(printer, region, drawingWidth());
    // Keep the preview's space in the layout even when the current values
    // are invalid; never show a stale printable page as if it were current.
    preview->setVisible(fitsPage);
    if (fitsPage)
        preview->updatePreview();
    printButton->setEnabled(canPrint());
    if (!destinationValid())
        status->setText(tr("The selected printer is unavailable. Choose another destination."));
    else if (!layoutValid)
        status->setText(tr("The margins do not fit the selected paper."));
    else if (!fitsPage)
        status->setText(tr("The requested physical size does not fit the printable page. Choose a smaller width, a larger paper size, or fit to page."));
    else if (!previewValid)
        status->setText(tr("Could not render the print preview."));
    else
        status->setText(tr("Printed drawing: %1 × %2 mm")
             .arg(QLocale().toString(mmWidth, 'f', 2), QLocale().toString(mmHeight, 'f', 2)));
}

void PrintPreview::print() {
    if (!canPrint())
        return;
    if (!pdfDestination()) {
        // Validate the exact device again; never silently print to the default
        // if the selected printer has disappeared while preview was open.
        if (!QPrinterInfo::availablePrinterNames().contains(destination->currentData().toString())) {
            layoutValid = false;
            refresh();
            status->setText(tr("The selected printer is unavailable. Choose another destination."));
            Diagnostics::event("print.failed", "error");
            return;
        }
        printer.setCopyCount(copies->isEnabled() ? copies->value() : 1);
        if (canvas.printPage(printer, region, drawingWidth())) {
            Diagnostics::event("print.succeeded");
            accept();
            return;
        }
    } else {
        QString path = printer.outputFileName();
        if (path.isEmpty()) {
            QFileDialog dialog(this, tr("Save printed PDF"), printer.docName() + ".pdf", tr("PDF document (*.pdf)"));
            dialog.setObjectName("printedPdfFile");
            dialog.setOption(QFileDialog::DontUseNativeDialog);
            dialog.setAcceptMode(QFileDialog::AcceptSave);
            dialog.setDefaultSuffix("pdf");
            connect(this, &QDialog::finished, &dialog, &QDialog::reject);
            if (dialog.exec() != QDialog::Accepted || !isVisible())
                return;
            path = dialog.selectedFiles().first();
        }
        auto validate = [this, path](const QString &target) {
            const auto result = PublicationDestination::checkTarget(path, ".pdf", protectedNativePaths, target);
            if (result == PublicationDestination::Result::Allowed)
                return true;
            // Leave the preview open and let the user choose a new filename.
            printer.setOutputFileName({});
            printer.setOutputFormat(QPrinter::PdfFormat);
            Diagnostics::event("print.path_rejected", "warning");
            status->setText(PublicationDestination::message(result, ".pdf"));
            return false;
        };
        const auto target = DocumentIo::canonicalTarget(path);
        if (!validate(target))
            return;

        // Render to a temporary PDF first. Cancelling or a failed print cannot
        // truncate the selected destination. Preserve the preview page layout.
        QTemporaryFile temporary(QFileInfo(target).absolutePath() + "/.graphtype-print-XXXXXX.pdf");
        if (temporary.open()) {
            const auto tempPath = temporary.fileName();
            temporary.close();
            printer.setOutputFileName(tempPath);
            printer.setCopyCount(1);
            const bool rendered = canvas.printPage(printer, region, drawingWidth());
            // The rendering interval must not create a hole in path protection.
            if (!validate(target))
                return;
            QFile generated(tempPath);
            QSaveFile output(target);
            output.setDirectWriteFallback(false);
            if (rendered && generated.open(QIODevice::ReadOnly) && output.open(QIODevice::WriteOnly)) {
                bool ok = true;
                while (!generated.atEnd()) {
                    const auto chunk = generated.read(65536);
                    if (chunk.isEmpty() || output.write(chunk) != chunk.size()) {
                        ok = false;
                        break;
                    }
                }
                if (ok && !validate(target)) {
                    output.cancelWriting();
                    return;
                }
                if (ok && output.commit()) {
                    printer.setOutputFileName(path);
                    Diagnostics::event("print.succeeded");
                    accept();
                    return;
                }
            }
        }
        // A user-selected path must be confirmed again if retrying, including
        // a failure to allocate the temporary file.
        printer.setOutputFileName({});
        printer.setOutputFormat(QPrinter::PdfFormat);
    }
    Diagnostics::event("print.failed", "error");
    status->setText(tr("Could not print the drawing. Check the printer and try again."));
}
