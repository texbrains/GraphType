#include "test_helpers.h"
#include "print_preview.h"
#include "publication_destination.h"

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
#include <QMessageBox>
#include <QJsonDocument>
#include <QLocale>
#include <QPrintPreviewWidget>
#include <QPushButton>
#include <QRegularExpression>
#include <QTemporaryDir>
#include <QTimer>
#include <cmath>
#include <filesystem>

namespace {
// Delay the real Rust PDF reply, exercising Studio's nested modal loop and
// request serialization without replacing its publication engine or canvas.
class PrintDelayEngine final : public Engine {
public:
    struct Response {
        quint64 generation, ticket;
        QJsonObject object;
    };

    PrintDelayEngine() : backend(makeEngine()) {
        connect(backend.get(), &Engine::reply, this, [this](quint64 generation, quint64 ticket, const QJsonObject &object) {
            if (ticket == printTicket)
                held = Response{generation, ticket, object};
            else
                emit reply(generation, ticket, object);
        });
        connect(backend.get(), &Engine::lost, this, &Engine::lost);
    }

    void send(quint64 generation, quint64 ticket, const QJsonObject &command) override {
        if (command["op"] == "export" && command.contains("page"))
            printTicket = ticket;
        backend->send(generation, ticket, command);
    }

    void release() {
        check(held.has_value(), "Missing delayed native print response");
        const auto response = std::exchange(held, std::nullopt).value();
        emit reply(response.generation, response.ticket, response.object);
    }

    std::optional<Response> held;
private:
    std::unique_ptr<Engine> backend;
    quint64 printTicket = 0;
};

void checkCancelNativePrintInFlight(const QString &source, QTemporaryDir &folder) {
    auto backend = std::make_unique<PrintDelayEngine>();
    auto *engine = backend.get();
    Studio studio(std::move(backend));
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<QPlainTextEdit *>();
    editor->setPlainText(source);
    editor->setFocus();
    ctrlEnter(editor);
    waitIdle(studio);

    const auto pdf = folder.filePath("delayed-cancel.pdf");
    bool opened = false, chose = false, cancelled = false;
    QTimer driver;
    driver.setInterval(20);
    QObject::connect(&driver, &QTimer::timeout, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        if (!modal)
            return;
        if (auto *save = qobject_cast<QFileDialog *>(modal)) {
            if (chose)
                return;
            check(save->objectName() == "printedPdfFile", "Unexpected delayed PDF chooser");
            const QFileInfo chosen(pdf);
            save->setDirectory(chosen.absolutePath());
            auto *filename = save->findChild<QLineEdit *>("fileNameEdit");
            auto *buttons = save->findChild<QDialogButtonBox *>();
            auto *submit = buttons ? buttons->button(QDialogButtonBox::Save) : nullptr;
            check(filename && submit, "Missing delayed print path");
            filename->setText(chosen.fileName());
            chose = true;
            QTimer::singleShot(0, submit, &QPushButton::click);
        } else {
            check(modal->objectName() == "printPreviewDialog", "Unexpected delayed print preview");
            auto *action = modal->findChild<QPushButton *>("previewPrint");
            check(action, "Missing delayed print action");
            if (!opened) {
                opened = true;
                auto *dest = modal->findChild<QComboBox *>("printDestination");
                dest->setCurrentIndex(dest->count() - 1);
                QTimer::singleShot(0, action, &QPushButton::click);
            } else if (engine->held) {
                check(!action->isEnabled() && engine->held->object["ok"].toBool(),
                      "Generation was not locked or the real native PDF request failed");
                cancelled = true;
                modal->reject();
            }
        }
    });
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &studio, [] { qFatal("Delayed native print cancellation timed out"); });
    timeout.start(15000);
    driver.start();
    studio.findChild<QAction *>("print")->trigger();
    driver.stop();
    timeout.stop();
    check(opened && chose && cancelled && engine->held && !studio.idle() && !QFile::exists(pdf),
          "Cancelling a native PDF in flight did not preserve the pending session request");
    std::optional<bool> saved;
    studio.saveFile(folder.filePath("after-delayed-print.gtype"), [&](bool ok) { saved = ok; });
    check(!saved.has_value(), "A queued operation bypassed the pending native PDF reply");
    engine->release();
    waitIdle(studio);
    check(saved == true && editor->toPlainText() == source && !QFile::exists(pdf),
          "Cancelled native PDF reply wrote a file or broke the next queued operation");
}
}

void checkPrintPreview() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<QPlainTextEdit *>();
    editor->setPlainText("A=(0,0)\nB=(4,2)\ns=segment(A,B)\ncaption=text(A,\"Native print fixture 中文\")");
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
    // Standalone dialog tests still use the same real native engine as
    // Studio. The end-to-end action below tests Studio's modal queue.
    Session reference;
    check(request(reference, {{"op", "apply"}, {"source", source}})["ok"].toBool(),
          "Could not prepare reference print document");
    QJsonObject pdfCommand;
    PrintPreview::PdfRequest nativeRequest = [&](const QJsonObject &command, PrintPreview::PdfReply done) {
        pdfCommand = command;
        reference.enqueue([command, done = std::move(done)](Session::Step step) {
            step.request(command, [step, done](const QJsonObject &reply) {
                done(reply);
                step.finish(reply["ok"].toBool());
            });
        });
    };
    PrintPreview dialog(&studio, *canvas, printer, region, width, 0., {}, nativeRequest);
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
    auto *fitPage = dialog.findChild<QPushButton *>("printFitPage");
    auto *zoomIn = dialog.findChild<QPushButton *>("printZoomIn");
    auto *zoomOut = dialog.findChild<QPushButton *>("printZoomOut");
    const auto zoomDisplay = dialog.findChild<QLabel *>("printZoomPercent");
    const auto cancelButton = dialog.findChild<QPushButton *>("printCancel");
    check(fitPage && zoomIn && zoomOut && zoomDisplay && cancelButton
          && fitPage->text() == (chinese ? "适合整页" : "Fit page")
          && cancelButton->text() == (chinese ? "取消" : "Cancel"),
          "Preview zoom or cancel labels are not localized");
    const auto pageZoom = preview->zoomFactor();
    check(!fitPage->isEnabled() && !zoomDisplay->text().isEmpty(),
          "A fitted print preview must disable the fit action and show its zoom");
    zoomIn->click();
    check(preview->zoomFactor() > pageZoom && fitPage->isEnabled() && dialog.drawingWidth() == width,
          "Zoom in must change only the preview and allow fitting again");
    zoomOut->click();
    check(dialog.drawingWidth() == width && fitPage->isEnabled(), "Zoom out changed the physical width");
    fitPage->click();
    check(!fitPage->isEnabled() && preview->zoomMode() == QPrintPreviewWidget::FitInView
          && std::abs(preview->zoomFactor() - pageZoom) < 0.01 && dialog.drawingWidth() == width,
          "Fit page did not restore the page preview independently of physical size");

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
    waitFor([&] { return dialog.result() == QDialog::Accepted; }, "Direct native PDF print failed");
    check(pdfCommand["op"] == "export" && pdfCommand["format"] == "pdf"
          && pdfCommand["page"].isObject() && std::abs(pdfCommand["width"].toDouble() - width) < 0.01,
          "Printed PDF request did not preserve the native publication width and page");
    QFile file(printer.outputFileName());
    check(file.open(QIODevice::ReadOnly), "Missing print PDF");
    const auto pdf = file.readAll();
    check(pdf.startsWith("%PDF-") && pdf.contains("/ToUnicode") && pdf.contains("BT")
          && pdf.contains(" re W n"),
          "Native printed PDF did not retain searchable text and drawing-region clipping");
    const auto match = QRegularExpression(R"(/MediaBox\s*\[\s*0\s+0\s+([0-9.]+)\s+([0-9.]+)\s*\])")
        .match(QString::fromLatin1(pdf));
    check(match.hasMatch() && std::abs(match.captured(1).toDouble() - 842.) < 2.
              && std::abs(match.captured(2).toDouble() - 595.) < 2.,
          "Printer PDF page size differs from preview landscape A4");

    // Cancellation while native generation is in flight must discard the
    // response. Rejected responses must reopen the same preview for retry.
    {
        QPrinter pendingPrinter(QPrinter::HighResolution);
        pendingPrinter.setOutputFormat(QPrinter::PdfFormat);
        pendingPrinter.setPageSize(QPageSize(QPageSize::A4));
        const auto pendingPath = folder.filePath("cancelled-native.pdf");
        pendingPrinter.setOutputFileName(pendingPath);
        PrintPreview::PdfReply held;
        PrintPreview pending(&studio, *canvas, pendingPrinter, region, 0., 0., {},
            [&](const QJsonObject &, PrintPreview::PdfReply done) { held = std::move(done); });
        pending.show();
        QApplication::processEvents();
        auto *save = pending.findChild<QPushButton *>("previewPrint");
        save->click();
        check(bool(held) && !save->isEnabled(), "Native PDF request did not lock duplicate saves");
        held({{"ok", false}, {"error", "fixture failure"}});
        check(pending.isVisible() && save->isEnabled() && pendingPrinter.outputFileName().isEmpty()
              && pending.findChild<QLabel *>("printStatus")->text() == "fixture failure"
              && !QFile::exists(pendingPath), "Native PDF error did not leave preview retryable");
        pendingPrinter.setOutputFileName(pendingPath);
        save->click();
        check(bool(held) && !save->isEnabled(), "PDF retry could not be requested");
        pending.reject();
        held({{"ok", true}, {"base64", QString::fromLatin1(pdf.toBase64())}});
        check(!QFile::exists(pendingPath), "Cancelled native PDF reply wrote a file");
    }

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
    const auto directBytes = direct.readAll();
    check(directBytes.startsWith("%PDF-") && directBytes.contains("/ToUnicode") && directBytes.contains(" re W n"),
          "Studio printed PDF did not use the native searchable publication engine");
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

    checkCancelNativePrintInFlight(source, folder);

    // A real Studio print action must not overwrite its native file, even
    // when the system's ordinary overwrite confirmation was accepted.
    const auto nativeFile = folder.filePath("protected.gtype");
    std::optional<bool> stored;
    studio.saveFile(nativeFile, [&](bool ok) { stored = ok; });
    waitFor([&] { return stored.has_value(); }, "Cannot prepare protected native drawing");
    check(*stored, "Cannot save protected native drawing");
    auto read = [](const QString &name) {
        QFile file(name);
        check(file.open(QIODevice::ReadOnly), "Cannot inspect publication protection fixture");
        return file.readAll();
    };
    const auto original = read(nativeFile);
    check(QJsonDocument::fromJson(original).isObject(), "Invalid native regression fixture");
    const auto retryPath = folder.filePath("safe-retry.pdf");
    bool protectionPreview = false, choseNative = false, overwriteAccepted = false;
    bool rejectedNative = false, choseRetry = false;
    const auto protectedMessage = PublicationDestination::message(
        PublicationDestination::Result::ProtectedDrawing, ".pdf");
    QTimer protection;
    protection.setInterval(20);
    QObject::connect(&protection, &QTimer::timeout, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        if (!modal)
            return;
        if (auto *prompt = qobject_cast<QMessageBox *>(modal)) {
            if (overwriteAccepted)
                return;
            check(choseNative && prompt->text().contains("protected.gtype"),
                  "Unexpected native-file overwrite prompt");
            auto *yes = prompt->button(QMessageBox::Yes);
            check(yes, "Missing native-file overwrite confirmation");
            overwriteAccepted = true;
            QTimer::singleShot(0, yes, &QAbstractButton::click);
            return;
        }
        if (auto *save = qobject_cast<QFileDialog *>(modal)) {
            if ((!rejectedNative && choseNative) || (rejectedNative && choseRetry))
                return;
            check(save->objectName() == "printedPdfFile", "Unexpected protection chooser");
            const auto target = rejectedNative ? retryPath : nativeFile;
            const QFileInfo chosen(target);
            save->setDirectory(chosen.absolutePath());
            auto *filename = save->findChild<QLineEdit *>("fileNameEdit");
            auto *buttons = save->findChild<QDialogButtonBox *>();
            auto *submit = buttons ? buttons->button(QDialogButtonBox::Save) : nullptr;
            check(filename && submit, "Missing publication path editor");
            filename->setText(chosen.fileName());
            check(save->selectedFiles() == QStringList{chosen.absoluteFilePath()},
                  "Protection test did not select the actual native filename");
            check(submit->isEnabled(), "File chooser did not allow the explicit filename");
            if (rejectedNative)
                choseRetry = true;
            else
                choseNative = true;
            QTimer::singleShot(0, submit, &QPushButton::click);
            return;
        }
        check(modal->objectName() == "printPreviewDialog", "Unexpected protection dialog");
        auto *action = modal->findChild<QPushButton *>("previewPrint");
        check(action, "Missing print action in protection preview");
        if (!protectionPreview) {
            protectionPreview = true;
            auto *dest = modal->findChild<QComboBox *>("printDestination");
            dest->setCurrentIndex(dest->count() - 1); // built-in Save PDF only
            check(dest->currentData().toString().isEmpty(), "Protection test must not use a native printer");
            QTimer::singleShot(0, action, &QPushButton::click);
        } else if (overwriteAccepted && !rejectedNative
                   && modal->findChild<QLabel *>("printStatus")->text() == protectedMessage) {
            check(read(nativeFile) == original, "Native document was overwritten by PDF");
            check(action->isEnabled(), "Rejecting native path disabled retry");
            rejectedNative = true;
            QTimer::singleShot(0, action, &QPushButton::click);
        }
    });
    protection.start();
    timeout.start(15000);
    printAction->trigger();
    waitIdle(studio);
    protection.stop();
    timeout.stop();
    check(protectionPreview && choseNative && overwriteAccepted && rejectedNative && choseRetry,
          "Actual print native-path rejection and retry did not complete");
    check(read(nativeFile) == original && read(retryPath).startsWith("%PDF-"),
          "Print retry failed or native document bytes changed");
    check(editor->toPlainText() == source && !studio.isWindowModified(),
          "Protection print changed the saved drawing");

    // Extension case, nonnative aliases and unrelated native drawings must
    // also be protected, including a programmatically supplied print path.
    const auto unrelated = folder.filePath("unrelated.GTYPE");
    const auto disguised = folder.filePath("renamed.pdf");
    check(QFile::copy(nativeFile, unrelated) && QFile::copy(nativeFile, disguised),
          "Cannot create unrelated native fixtures");
    using PublicationDestination::Result;
    const QStringList protectedPaths{nativeFile};
    const auto safeA = folder.filePath("safe-a.pdf");
    const auto safeB = folder.filePath("safe-b.pdf");
    check(PublicationDestination::checkTarget(safeA, ".pdf", protectedPaths,
                                                DocumentIo::canonicalTarget(safeA)) == Result::Allowed
              && PublicationDestination::checkTarget(safeA, ".pdf", protectedPaths,
                                                      DocumentIo::canonicalTarget(safeB)) == Result::UnsafeDestination,
          "Canonical output snapshot did not detect a changed destination");
    check(PublicationDestination::check(unrelated, ".pdf", protectedPaths) == Result::NativeDrawing
          && PublicationDestination::check(disguised, ".pdf", protectedPaths) == Result::NativeDrawing,
          "Native file is not protected by extension/content");

    const auto hard = folder.filePath("hardlink.pdf");
    const auto sym = folder.filePath("symlink.svg");
    auto fsPath = [](const QString &path) { return std::filesystem::path(path.toStdU16String()); };
    std::error_code error;
    std::filesystem::create_hard_link(fsPath(nativeFile), fsPath(hard), error);
    if (!error)
        check(PublicationDestination::check(hard, ".pdf", protectedPaths) == Result::ProtectedDrawing,
              "Hardlink alias of the current document was not protected");
    else
        qInfo() << "Hardlink protection fixture unavailable:" << error.value();
    error.clear();
    std::filesystem::create_symlink(fsPath(nativeFile), fsPath(sym), error);
    if (!error)
        check(PublicationDestination::check(sym, ".svg", protectedPaths) == Result::ProtectedDrawing,
              "Symbolic link alias of the current document was not protected");
    else
        qInfo() << "Symlink protection fixture unavailable:" << error.value();
    if (!error) {
        const auto link = folder.filePath("retargetable.pdf");
        check(QFile::copy(retryPath, safeA) && QFile::copy(retryPath, safeB), "Cannot prepare safe output aliases");
        std::filesystem::create_symlink(fsPath(safeA), fsPath(link), error);
        check(!error, "Cannot create safe output alias");
        const auto captured = DocumentIo::canonicalTarget(link);
        check(PublicationDestination::checkTarget(link, ".pdf", protectedPaths, captured) == Result::Allowed,
              "Unchanged safe publication alias rejected");
        std::filesystem::remove(fsPath(link), error);
        check(!error, "Cannot remove scratch output alias");
        std::filesystem::create_symlink(fsPath(safeB), fsPath(link), error);
        check(!error && PublicationDestination::checkTarget(link, ".pdf", protectedPaths, captured) == Result::UnsafeDestination,
              "Retargeted publication alias was accepted against an old canonical snapshot");
    }
#ifdef Q_OS_WIN
    const auto upper = QFileInfo(nativeFile).absolutePath() + "/PROTECTED.GTYPE";
    check(PublicationDestination::check(upper, ".pdf", protectedPaths) == Result::ProtectedDrawing,
          "Windows case alias of the current document was not protected");
#endif

    for (const auto &name : {unrelated, disguised}) {
        QPrinter deniedPrinter(QPrinter::HighResolution);
        deniedPrinter.setOutputFormat(QPrinter::PdfFormat);
        deniedPrinter.setOutputFileName(name);
        deniedPrinter.setOutputFormat(QPrinter::PdfFormat);
        check(deniedPrinter.outputFileName() == name, "Preset native print path not set");
        PrintPreview denied(&studio, *canvas, deniedPrinter, region, 0., 0., protectedPaths);
        denied.show();
        QApplication::processEvents();
        denied.findChild<QPushButton *>("previewPrint")->click();
        check(denied.isVisible() && deniedPrinter.outputFileName().isEmpty()
              && denied.findChild<QLabel *>("printStatus")->text()
                 == PublicationDestination::message(Result::NativeDrawing, ".pdf")
              && read(name) == original,
              "Preset native print destination was written or preview did not survive rejection");
        denied.reject();
    }

    // Every export writer must share the same protection policy, and an
    // unrelated native drawing renamed to a valid output extension is unsafe.
    const QStringList formats{"svg", "svg-text", "svg-embedded", "tikz", "pdf", "emf"};
    for (const auto &format : formats) {
        const QString suffix = format == "tikz" ? ".tex" : format.startsWith("svg") ? ".svg" : "." + format;
        const auto alias = folder.filePath("disguised-" + format + suffix);
        check(QFile::copy(nativeFile, alias), "Cannot prepare export alias");
        for (const auto &destination : {nativeFile, unrelated, alias}) {
            std::optional<bool> exported;
            studio.exportFile(destination, format, [&](bool ok) { exported = ok; });
            waitFor([&] { return exported.has_value(); }, "Protected export did not finish");
            check(!*exported && read(destination) == original, "Export overwrote a native drawing");
        }
    }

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