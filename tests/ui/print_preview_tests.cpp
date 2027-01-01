#include "test_helpers.h"
#include "print_preview.h"

#include <QAction>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QDialogButtonBox>
#include <QLineEdit>
#include <QFile>
#include <QFileDialog>
#include <QFileInfo>
#include <QPrinterInfo>
#include <QSpinBox>
#include <QLabel>
#include <QLocale>
#include <QPrintPreviewWidget>
#include <QPushButton>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTimer>
#include <cmath>

void checkPrintPreview() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<QPlainTextEdit *>();
    editor->setPlainText("A=(0,0)\nB=(4,2)\ns=segment(A,B)");
    editor->setFocus();
    ctrlEnter(editor);
    waitIdle(studio);
    auto *canvas = studio.findChild<Canvas *>();
    const auto source = editor->toPlainText();
    const auto modified = studio.isWindowModified();
    const QRectF region = canvas->contentBounds();
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create print fixture");
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    printer.setOutputFileName(folder.filePath("print.pdf"));
    printer.setPageSize(QPageSize(QPageSize::A4));
    printer.setPageOrientation(QPageLayout::Portrait);
    constexpr double width = 85. / (25.4 / 96.);
    PrintPreview dialog(&studio, *canvas, printer, region, width);
    dialog.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    dialog.show();
    QApplication::processEvents();
    auto *preview = dialog.findChild<QPrintPreviewWidget *>("printPreview");
    auto *print = dialog.findChild<QPushButton *>("previewPrint");
    check(preview && preview->pageCount() == 1 && print->isEnabled() && dialog.canPrint(),
          "The real drawing did not generate a preview page");
    check(!QFile::exists(printer.outputFileName()), "Preview physically generated output");
    check(dialog.drawingWidth() == width, "Preview changed the selected physical width");
    const bool chinese = QLocale().language() == QLocale::Chinese;
    check(dialog.windowTitle() == (chinese ? "打印预览" : "Print preview"),
          "Print preview did not use the active language");

    auto *physical = dialog.findChild<QDoubleSpinBox *>("printWidth");
    physical->setValue(1000.);
    check(!dialog.canPrint() && !print->isEnabled(), "An oversized physical figure could be printed");
    auto *scale = dialog.findChild<QComboBox *>("printScale");
    scale->setCurrentIndex(0);
    check(dialog.canPrint() && print->isEnabled() && dialog.drawingWidth() == 0.,
          "Fit-to-page did not restore a printable preview");
    auto *margin = dialog.findChild<QDoubleSpinBox *>("printLeft");
    margin->setValue(1000.);
    check(!dialog.canPrint(), "Invalid paper margins were accepted");
    margin->setValue(12.);
    check(dialog.canPrint(), "Corrected margins did not restore preview");
    dialog.findChild<QComboBox *>("printOrientation")->setCurrentIndex(1);
    check(printer.pageLayout().orientation() == QPageLayout::Landscape && dialog.canPrint(),
          "Paper orientation did not regenerate preview");

    scale->setCurrentIndex(1);
    physical->setValue(85.);
    check(dialog.canPrint(), "Physical width no longer printable after setting orientation");
    dialog.reject();
    check(!QFile::exists(printer.outputFileName()), "Cancel unexpectedly printed");
    check(editor->toPlainText() == source && studio.isWindowModified() == modified,
          "Print preview changed the document");

    // Exercise device changes against the actual installed virtual device
    // when present. Do not click its Print action or spool anything.
    auto *device = dialog.findChild<QComboBox *>("printDestination");
    const int microsoft = device->findData("Microsoft Print to PDF");
    qInfo() << "Integrated print destinations:" << QPrinterInfo::availablePrinterNames();
    if (microsoft >= 0) {
        dialog.show();
        device->setCurrentIndex(microsoft);
        check(printer.outputFormat() == QPrinter::NativeFormat
                  && printer.printerName() == "Microsoft Print to PDF"
                  && preview->pageCount() == 1 && dialog.canPrint(),
              "Real virtual printer did not regenerate a valid device preview");
        device->setCurrentIndex(device->count() - 1);
        check(printer.outputFormat() == QPrinter::PdfFormat
                  && printer.outputFileName().isEmpty() && dialog.canPrint(),
              "Switching back to built-in PDF did not regenerate preview");
        printer.setOutputFileName(folder.filePath("print.pdf"));
        check(!QFile::exists(printer.outputFileName()), "Device preview created output");
    }

    // The actual dialog's action writes an isolated PDF without a system
    // print dialog. A preselected file simulates the confirmed save path.
    dialog.show();
    print->click();
    check(dialog.result() == QDialog::Accepted, "Direct PDF print failed");
    QFile file(printer.outputFileName());
    check(file.open(QIODevice::ReadOnly), "Missing print PDF");
    const auto pdf = file.readAll();
    check(pdf.startsWith("%PDF-"), "Invalid printer PDF");
    const auto match = QRegularExpression(R"(/MediaBox\s*\[\s*0\s+0\s+([0-9.]+)\s+([0-9.]+)\s*\])")
        .match(QString::fromLatin1(pdf));
    check(match.hasMatch() && std::abs(match.captured(1).toDouble() - 842.) < 2.
              && std::abs(match.captured(2).toDouble() - 595.) < 2.,
          "Printer PDF page size differs from preview landscape A4");

    // Fixed publication scale is an actual selectable print mode, not a
    // one-time width copied from a previous dialog.
    {
        QPrinter fixedPrinter(QPrinter::HighResolution);
        fixedPrinter.setOutputFormat(QPrinter::PdfFormat);
        fixedPrinter.setPageSize(QPageSize(QPageSize::A4));
        fixedPrinter.setPageOrientation(QPageLayout::Landscape);
        constexpr double modelMm = .5;
        PrintPreview fixed(&studio, *canvas, fixedPrinter, region, 0., modelMm);
        const auto method = fixed.findChild<QComboBox *>("printScale");
        check(method->currentData() == "document", "Document print scale not selected by default");
        const auto mm = fixed.findChild<QDoubleSpinBox *>("printWidth");
        const auto expected = region.width() / canvas->worldScale() * modelMm;
        check(std::abs(mm->value() - expected) < .001, "Document print width is wrong");
        fixed.findChild<QComboBox *>("printRegionMode")->setCurrentIndex(2);
        check(std::abs(mm->value() - 900. / canvas->worldScale() * modelMm) < .001,
              "Changing crop did not recompute fixed document print size");
        fixed.reject();
    }

    // Actual Studio action must open exactly one print preview, including
    // destination, supported paper, region and actual dimensions.
    bool sawPreview = false, sawSave = false;
    const auto target = folder.filePath("studio-direct.pdf");
    QTimer driver;
    driver.setInterval(20);
    QObject::connect(&driver, &QTimer::timeout, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        if (!modal)
            return;
        if (auto *save = qobject_cast<QFileDialog *>(modal)) {
            check(save->objectName() == "printedPdfFile" && save->acceptMode() == QFileDialog::AcceptSave,
                  "Unexpected PDF destination chooser");
            // A nonnative QFileDialog can ignore selectFile() for a new file
            // when the filename edit already contains the suggested basename
            // (reproduced with Qt 6.12.1 on Linux). Drive the actual editor and
            // Save button instead; verify the selected path before submitting.
            const QFileInfo chosen(target);
            save->setDirectory(chosen.absolutePath());
            auto *filename = save->findChild<QLineEdit *>("fileNameEdit");
            auto *buttons = save->findChild<QDialogButtonBox *>();
            auto *submit = buttons ? buttons->button(QDialogButtonBox::Save) : nullptr;
            check(filename && submit, "Missing PDF filename editor or Save button");
            filename->setText(chosen.fileName());
            check(save->selectedFiles() == QStringList{chosen.absoluteFilePath()},
                  "PDF filename editor did not select the exact destination");
            check(submit->isEnabled(), "PDF Save button did not accept the filename");
            sawSave = true;
            submit->click();
            return;
        }
        check(modal->objectName() == "printPreviewDialog", "Unexpected second print dialog");
        if (sawPreview)
            return;
        sawPreview = true;
        auto *dest = modal->findChild<QComboBox *>("printDestination");
        auto *crop = modal->findChild<QComboBox *>("printRegionMode");
        auto *printScale = modal->findChild<QComboBox *>("printScale");
        check(dest && crop && crop->count() == 4 && crop->currentIndex() == 0,
              "Integrated print destination or region missing");
        const int count = dest->count();
        check(count == QPrinterInfo::availablePrinterNames().size() + 1,
              "Installed printers and PDF destination are not listed");
        // Only switch actual devices for preview. Never submit a native job.
        for (int i = 0; i < count - 1; ++i) {
            dest->setCurrentIndex(i);
            check(modal->findChild<QComboBox *>("printPaper")->count() > 0,
                  "Device paper list is empty");
        }
        dest->setCurrentIndex(count - 1);
        check(!modal->findChild<QSpinBox *>("printCopies")->isEnabled(),
              "PDF should produce one page");
        crop->setCurrentIndex(3);
        modal->findChild<QDoubleSpinBox *>("printRegionLeft")->setValue(-100.);
        modal->findChild<QDoubleSpinBox *>("printRegionTop")->setValue(-50.);
        modal->findChild<QDoubleSpinBox *>("printRegionWidth")->setValue(900.);
        modal->findChild<QDoubleSpinBox *>("printRegionHeight")->setValue(600.);
        printScale->setCurrentIndex(printScale->findData("height"));
        modal->findChild<QDoubleSpinBox *>("printHeight")->setValue(64.);
        check(std::abs(modal->findChild<QDoubleSpinBox *>("printWidth")->value() - 96.) < .01,
              "Print height mode or custom crop did not preserve the aspect ratio");
        check(!QFile::exists(target), "Preview unexpectedly printed a file");
        auto *action = modal->findChild<QPushButton *>("previewPrint");
        check(action && action->isEnabled(), "Integrated PDF preview is not printable");
        // Trigger outside the timer handler so it can drive the file dialog.
        QTimer::singleShot(0, action, &QPushButton::click);
    });
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &studio, [] {
        qFatal("Integrated print action did not complete");
    });
    auto *printAction = studio.findChild<QAction *>("print");
    check(printAction && printAction->isEnabled(), "Studio print action is unavailable");
    driver.start();
    timeout.start(20000);
    printAction->trigger();
    waitIdle(studio);
    driver.stop();
    timeout.stop();
    QFile direct(target);
    check(sawPreview, "Studio print action did not open the preview");
    check(sawSave, "Studio print action did not request the exact PDF destination");
    check(direct.open(QIODevice::ReadOnly), "Studio print action did not write the confirmed PDF filename");
    check(direct.read(5) == "%PDF-", "Studio print output was not a PDF");
    check(editor->toPlainText() == source && studio.isWindowModified() == modified,
          "Studio print action changed the drawing");

    // Actual Studio cancellation skips every downstream dialog and writes nothing.
    QTimer cancel;
    cancel.setInterval(20);
    QObject::connect(&cancel, &QTimer::timeout, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        if (modal) {
            check(modal->objectName() == "printPreviewDialog", "Cancel encountered a second print dialog");
            modal->reject();
        }
    });
    cancel.start();
    timeout.start(5000);
    printAction->trigger();
    waitIdle(studio);
    cancel.stop();
    timeout.stop();
    check(editor->toPlainText() == source && studio.isWindowModified() == modified,
          "Print cancellation changed the drawing");

    // A cancelled PDF filename chooser must return to the same preview.
    bool sawCancelledSave = false, returnedToPreview = false;
    QTimer cancelSave;
    cancelSave.setInterval(20);
    QObject::connect(&cancelSave, &QTimer::timeout, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        if (!modal) return;
        if (qobject_cast<QFileDialog *>(modal)) {
            check(modal->objectName() == "printedPdfFile", "Unexpected PDF chooser on cancellation");
            sawCancelledSave = true;
            modal->reject();
            return;
        }
        check(modal->objectName() == "printPreviewDialog", "Unexpected PDF cancel dialog");
        if (sawCancelledSave) {
            returnedToPreview = true;
            modal->reject();
        } else if (auto *button = modal->findChild<QPushButton *>("previewPrint")) {
            auto *dest = modal->findChild<QComboBox *>("printDestination");
            dest->setCurrentIndex(dest->count() - 1);
            QTimer::singleShot(0, button, &QPushButton::click);
        }
    });
    cancelSave.start();
    timeout.start(5000);
    printAction->trigger();
    waitIdle(studio);
    cancelSave.stop();
    timeout.stop();
    check(sawCancelledSave && returnedToPreview, "Cancelled filename did not return to print preview");

    // Optional visual evidence: generate the actual in-app preview from the
    // native Feuerbach example at its reference-paper crop, with no physical printer call.
    const auto screenshot = qEnvironmentVariable("GRAPHTYPE_PRINT_PREVIEW_SCREENSHOT");
    if (!screenshot.isEmpty()) {
        Studio example;
        example.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
        example.resize(1200,800);
        example.show();
        waitIdle(example);
        example.openFile(":/examples/feuerbach.gtype", [](bool ok) {
            check(ok, "Cannot open screenshot drawing");
        });
        waitIdle(example);
        auto *exampleCanvas=example.findChild<Canvas *>();
        QPrinter examplePrinter(QPrinter::HighResolution);
        examplePrinter.setOutputFormat(QPrinter::PdfFormat);
        examplePrinter.setOutputFileName(folder.filePath("never-printed-preview.pdf"));
        examplePrinter.setPageSize(QPageSize(QPageSize::A4));
        examplePrinter.setPageOrientation(QPageLayout::Landscape);
        PrintPreview shot(&example,*exampleCanvas,examplePrinter,QRectF(0,0,900,640),
                          200. / (25.4 / 96.));
        shot.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
        shot.findChild<QComboBox *>("printRegionMode")->setCurrentIndex(2);
        shot.show();
        QApplication::processEvents();
        check(shot.canPrint(),"Screenshot example preview cannot render");
        check(shot.grab().save(screenshot),"Could not save print preview evidence");
        auto *dest = shot.findChild<QComboBox *>("printDestination");
        const int native = dest->findData("Microsoft Print to PDF");
        if (native >= 0) {
            dest->setCurrentIndex(native);
            QApplication::processEvents();
            check(shot.canPrint(), "Native print preview screenshot cannot render");
            check(shot.grab().save(screenshot + ".native.png"), "Could not save native printer evidence");
        }
        shot.reject();
        check(!QFile::exists(examplePrinter.outputFileName()),"Preview screenshot printed a file");
    }
}