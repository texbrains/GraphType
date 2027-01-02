#include "print_preview.h"
#include "theme.h"
#include "canvas/canvas.h"
#include "publication_destination.h"
#include "diagnostics.h"

#include <QComboBox>
#include <QDialogButtonBox>
#include <QDoubleSpinBox>
#include <QJsonArray>
#include <QFileDialog>
#include <QFileInfo>
#include <QFormLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QLocale>
#include <QPageLayout>
#include <QPrintPreviewWidget>
#include <QGraphicsView>
#include <QPrinterInfo>
#include <QPointer>
#include <QPushButton>
#include <QSaveFile>
#include <QScopedValueRollback>
#include <QScrollArea>
#include <QSpinBox>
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
                           QStringList protectedPaths, PdfRequest requestPdf)
    : QDialog(parent), canvas(canvas), printer(printer), automaticRegion(requestedRegion),
      viewportRegion(canvas.visibleBounds()), region(requestedRegion), mmPerWorldUnit(documentMm),
      protectedNativePaths(std::move(protectedPaths)), requestPdf(std::move(requestPdf)) {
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
    // Qt owns the printed page; change only the preview view's surrounding desk.
    auto updateDesk = [this] {
        if (auto *view = preview->findChild<QGraphicsView *>())
            view->setBackgroundBrush(Theme::colors().desk);
    };
    updateDesk();
    connect(&Theme::controller(), &Theme::Controller::changed, this, updateDesk);

    auto *scroll = new QScrollArea;
    scroll->setWidgetResizable(true);
    scroll->setFrameShape(QFrame::NoFrame);
    scroll->setMinimumWidth(330);
    scroll->setMaximumWidth(420);
    auto *panel = new QWidget;
    auto *controls = new QVBoxLayout(panel);
    controls->setContentsMargins(8, 0, 8, 0);
    scroll->setWidget(panel);
    controlPanel = panel;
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
    destination->addItem(tr("Save as PDF (native export)"), QString());
    destination->setToolTip(tr("Use native PDF export to retain supported searchable text. Printer drivers may convert text to outlines."));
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

    // Keep view zoom together on the left and actual print/cancel actions on
    // the right. A zoom change must never alter the chosen physical size.
    auto *footer = new QHBoxLayout;
    fitButton = new QPushButton(tr("Fit page"));
    fitButton->setObjectName("printFitPage");
    fitButton->setToolTip(tr("Changes the preview zoom only, not the printed size."));
    zoomOutButton = new QPushButton(tr("Zoom out"));
    zoomOutButton->setObjectName("printZoomOut");
    zoomInButton = new QPushButton(tr("Zoom in"));
    zoomInButton->setObjectName("printZoomIn");
    zoomPercent = new QLabel;
    zoomPercent->setObjectName("printZoomPercent");
    zoomPercent->setAlignment(Qt::AlignCenter);
    zoomPercent->setMinimumWidth(52);
    for (auto *button : {fitButton, zoomOutButton, zoomInButton}) {
        button->setAutoDefault(false);
        button->setProperty("uiRole", "ghost");
    }
    footer->addWidget(fitButton);
    footer->addWidget(zoomOutButton);
    footer->addWidget(zoomPercent);
    footer->addWidget(zoomInButton);
    footer->addStretch();
    auto *buttons = new QDialogButtonBox;
    auto *cancel = buttons->addButton(tr("Cancel"), QDialogButtonBox::RejectRole);
    cancel->setObjectName("printCancel");
    cancel->setAutoDefault(false);
    printButton = buttons->addButton(tr("Print"), QDialogButtonBox::AcceptRole);
    printButton->setObjectName("previewPrint");
    printButton->setProperty("uiRole", "primary");
    // Enter in an editing field must not unexpectedly send a job.
    printButton->setAutoDefault(false);
    printButton->setDefault(false);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    connect(fitButton, &QPushButton::clicked, this, [this] { preview->fitInView(); refreshZoom(); });
    connect(zoomOutButton, &QPushButton::clicked, this, [this] { preview->zoomOut(); refreshZoom(); });
    connect(zoomInButton, &QPushButton::clicked, this, [this] { preview->zoomIn(); refreshZoom(); });
    connect(preview, &QPrintPreviewWidget::previewChanged, this, &PrintPreview::refreshZoom);
    connect(printButton, &QPushButton::clicked, this, &PrintPreview::print);
    footer->addWidget(buttons);
    layout->addLayout(footer);

    connect(preview, &QPrintPreviewWidget::paintRequested, this, [this](QPrinter *target) {
        previewValid = layoutValid && destinationValid() && fits(*target, region, drawingWidth());
        if (!previewValid)
            return;
        // At a physically exact fit the device-pixel preview rectangle may
        // round down slightly. Only clamp preview width for native PDF, whose
        // actual publication uses the unrounded physical millimeters.
        double previewWidth = drawingWidth();
        if (pdfDestination() && previewWidth > 0.) {
            const auto device = target->pageRect(QPrinter::DevicePixel);
            const double maxWidth = std::min(device.width(), device.height() * region.width() / region.height())
                                  * 96. / target->resolution();
            previewWidth = std::min(previewWidth, maxWidth);
        }
        previewValid = this->canvas.printPage(*target, region, previewWidth);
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
    if (printer.outputFormat() == QPrinter::PdfFormat) {
        const auto page = printer.pageLayout().paintRect(QPageLayout::Millimeter);
        if (!region.isValid() || !page.isValid() || !std::isfinite(width) || width < 0.)
            return false;
        const double maximum = std::min(page.width(), page.height() * region.width() / region.height())
                             / millimetersPerCssPixel;
        const double selected = width > 0. ? width : maximum;
        // Match the native PDF validation, including minimum region size.
        const double height = selected / region.width() * region.height();
        return std::isfinite(selected) && selected >= .25 && selected <= 1e6
               && std::isfinite(height) && height >= .25 && height <= 1e6
               && selected <= maximum + 1e-8;
    }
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
    const auto page = pdfDestination() ? printer.pageLayout().paintRect(QPageLayout::Millimeter)
                                       : printer.pageRect(QPrinter::Millimeter);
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
    printButton->setEnabled(canPrint() && !saving);
    refreshZoom();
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

void PrintPreview::refreshZoom() {
    const bool visible = previewValid && !preview->isHidden() && preview->pageCount() > 0;
    fitButton->setEnabled(visible && !saving && preview->zoomMode() != QPrintPreviewWidget::FitInView);
    zoomOutButton->setEnabled(visible && !saving);
    zoomInButton->setEnabled(visible && !saving);
    zoomPercent->setText(visible ? QLocale().toString(qRound(preview->zoomFactor() * 100.)) + "%" : QString());
}

void PrintPreview::print() {
    if (saving || !canPrint())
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
        savePdf(path);
        return;
    }
    Diagnostics::event("print.failed", "error");
    status->setText(tr("Could not print the drawing. Check the printer and try again."));
}


// The preview controls report millimeters; the Rust publication boundary
// accepts the same CSS pixels as ordinary export, independent of DPI.
QJsonObject PrintPreview::pdfCommand() const {
    const auto page = printer.pageLayout();
    const auto paperRect = page.fullRect(QPageLayout::Millimeter);
    const auto m = page.margins(QPageLayout::Millimeter);
    auto css = [](double mm) { return mm / millimetersPerCssPixel; };
    QJsonObject command{
        {"op", "export"}, {"format", "pdf"},
        {"region", QJsonArray{region.left(), region.top(), region.right(), region.bottom()}},
        {"page", QJsonObject{
            {"size", QJsonArray{css(paperRect.width()), css(paperRect.height())}},
            {"margins", QJsonArray{css(m.left()), css(m.top()), css(m.right()), css(m.bottom())}},
        }},
    };
    if (drawingWidth() > 0.)
        command.insert("width", drawingWidth());
    return command;
}

void PrintPreview::savingPdf(bool value) {
    saving = value;
    controlPanel->setEnabled(!value);
    printButton->setEnabled(!value && canPrint());
    refreshZoom();
    if (value)
        status->setText(tr("Saving PDF…"));
}

void PrintPreview::pdfFailed(const QString &message) {
    printer.setOutputFileName({});
    printer.setOutputFormat(QPrinter::PdfFormat);
    savingPdf(false);
    Diagnostics::event("print.failed", "error");
    status->setText(message.isEmpty() ? tr("Could not save the PDF. Check the destination and try again.") : message);
}

void PrintPreview::savePdf(const QString &path) {
    const auto target = DocumentIo::canonicalTarget(path);
    auto validate = [this, path, target] {
        const auto result = PublicationDestination::checkTarget(path, ".pdf", protectedNativePaths, target);
        if (result == PublicationDestination::Result::Allowed)
            return true;
        // Leave preview open and choose another path; a canonical target
        // cannot be redirected during the asynchronous engine request.
        Diagnostics::event("print.path_rejected", "warning");
        pdfFailed(PublicationDestination::message(result, ".pdf"));
        return false;
    };
    if (!validate())
        return;
    if (!requestPdf)
        return pdfFailed({});
    savingPdf(true);
    const QPointer<PrintPreview> guard(this);
    requestPdf(pdfCommand(), [guard, validate, path, target](const QJsonObject &result) {
        // User cancellation during generation discards this response.
        if (!guard || !guard->isVisible())
            return;
        if (!result["ok"].toBool())
            return guard->pdfFailed(result["error"].toString());
        const auto data = QByteArray::fromBase64(result["base64"].toString().toLatin1(),
                                                 QByteArray::AbortOnBase64DecodingErrors);
        if (!data.startsWith("%PDF-"))
            return guard->pdfFailed({});
        if (!validate())
            return;
        QSaveFile output(target);
        output.setDirectWriteFallback(false);
        if (!output.open(QIODevice::WriteOnly) || output.write(data) != data.size())
            return guard->pdfFailed({});
        if (!validate()) {
            output.cancelWriting();
            return;
        }
        if (!output.commit())
            return guard->pdfFailed({});
        guard->printer.setOutputFileName(path);
        guard->savingPdf(false);
        Diagnostics::event("print.succeeded");
        guard->accept();
    });
}
