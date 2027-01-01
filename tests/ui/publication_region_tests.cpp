#include "test_helpers.h"

#include <QCheckBox>
#include <QComboBox>
#include <QDialog>
#include <QDoubleSpinBox>
#include <QFile>
#include <QLabel>
#include <QLineEdit>
#include <QJsonDocument>
#include <cmath>
#include <QPrinter>
#include <QTemporaryDir>
#include <QTimer>

void checkPublicationRegion() {
    Studio studio;
    studio.resize(1200, 800);
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<QPlainTextEdit *>();
    auto *canvas = studio.findChild<Canvas *>();
    editor->setPlainText("A=(0,0)\nB=(4,2)\ns=segment(A,B)\nf=formula(B,\"x^2\")");
    ctrlEnter(editor);
    waitIdle(studio);
    auto *exportAction = studio.findChild<QAction *>("export");
    check(canvas && exportAction && exportAction->isEnabled(), "Publication action unavailable");
    const auto original = editor->toPlainText();
    bool dialogChecked = false;
    QTimer::singleShot(0, &studio, [&] {
        auto *dialog = studio.findChild<QDialog *>("publicationRegion");
        check(dialog && dialog->isVisible(), "Missing publication region options");
        auto *mode = dialog->findChild<QComboBox *>("publicationRegionMode");
        check(mode && mode->count() == 4 && mode->currentIndex() == 0,
              "Automatic finite content must be the default");
        mode->setCurrentIndex(3);
        auto field = [&](const QString &name, double value) {
            auto *spin = dialog->findChild<QDoubleSpinBox *>(name);
            check(spin && spin->isEnabled(), "Custom region field unavailable");
            spin->setValue(value);
        };
        field("regionLeft", -100.);
        field("regionTop", -50.);
        field("regionWidth", 900.);
        field("regionHeight", 600.);
        auto *sizing = dialog->findChild<QComboBox *>("publicationSizeMode");
        check(sizing && sizing->findData("width") >= 0, "Missing width mode");
        sizing->setCurrentIndex(sizing->findData("width"));
        field("publicationWidth", 127.);
        const auto text = dialog->findChild<QLabel *>("publicationDimensions")->text();
        check(text.contains("127.00") && text.contains("84.667"),
              "Publication must preserve aspect ratio");
        dialogChecked = true;
        dialog->reject();
    });
    exportAction->trigger();
    check(dialogChecked && editor->toPlainText() == original, "Export options modified the drawing");

    const QRectF crop(-100, -50, 900, 600);
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create export test directory");
    auto exportRegion = [&](const QString &format, const QString &suffix) {
        const QString path = folder.filePath(format + "." + suffix);
        std::optional<bool> result;
        studio.exportRegionFile(path, format, crop, 480., [&](bool ok) { result = ok; });
        waitFor([&] { return result.has_value(); }, "Region export timed out");
        check(*result, "Region export failed");
        QFile file(path);
        check(file.open(QIODevice::ReadOnly), "Cannot read region export");
        return file.readAll();
    };
    for (auto format : {"svg", "svg-text"}) {
        const auto svg = exportRegion(format, "svg");
        check(svg.contains("width=\"480\" height=\"320\" viewBox=\"-100 -50 900 600\""),
              "SVG region or physical size does not match");
    }
    const auto pdf = exportRegion("pdf", "pdf");
    check(pdf.contains("/MediaBox [0 0 360 240]"), "PDF physical page size differs");
    const auto tex = exportRegion("tikz", "tex");
    check(tex.contains("\\clip (0,0) rectangle (480,320);"), "TikZ page dimensions differ");
    const auto emf = exportRegion("emf", "emf");
    auto word = [&](qsizetype at) {
        quint32 result = 0;
        for (int i = 0; i < 4; ++i)
            result |= quint32(static_cast<quint8>(emf.at(at+i))) << (8*i);
        return result;
    };
    check(emf.size() > 88 && word(16) == 1919 && word(20) == 1279,
          "EMF region dimensions or reference resolution differ");
    QPrinter printer(QPrinter::HighResolution);
    printer.setOutputFormat(QPrinter::PdfFormat);
    const auto printed = folder.filePath("printed.pdf");
    printer.setOutputFileName(printed);
    check(canvas->printPage(printer, crop, 480.), "Region print failed");
    QFile file(printed);
    check(file.open(QIODevice::ReadOnly) && file.read(5) == "%PDF-", "Printed region is not a PDF");
    auto *scaleAction = studio.findChild<QAction *>("publicationScale");
    check(scaleAction && scaleAction->isEnabled(), "Document scale action unavailable");
    QTimer::singleShot(0, &studio, [&] {
        const auto dialog = studio.findChild<QDialog *>("documentScale");
        check(dialog && dialog->isVisible(), "Missing document scale dialog");
        dialog->findChild<QLineEdit *>("modelUnit")->setText("cm");
        dialog->findChild<QCheckBox *>("fixedPublicationScale")->setChecked(true);
        dialog->findChild<QDoubleSpinBox *>("mmPerWorldUnit")->setValue(12.7);
        dialog->accept();
    });
    scaleAction->trigger();
    waitIdle(studio);

    QTimer::singleShot(0, &studio, [&] {
        auto *dialog = studio.findChild<QDialog *>("publicationRegion");
        auto *mode = dialog->findChild<QComboBox *>("publicationRegionMode");
        mode->setCurrentIndex(2); // original paper
        auto *sizing = dialog->findChild<QComboBox *>("publicationSizeMode");
        check(sizing->currentData().toString() == "document", "Saved document scale not selected by default");
        const auto width = dialog->findChild<QDoubleSpinBox *>("publicationWidth");
        const auto height = dialog->findChild<QDoubleSpinBox *>("publicationHeight");
        check(std::abs(width->value() - 900. / canvas->worldScale() * 12.7) < 0.001,
              "Document scale did not convert world units to mm");
        sizing->setCurrentIndex(sizing->findData("height"));
        check(height->isEnabled() && !width->isEnabled(), "Explicit height mode unavailable");
        height->setValue(64.);
        check(std::abs(width->value() - 90.) < .001, "Explicit height did not preserve aspect ratio");
        dialog->reject();
    });
    exportAction->trigger();

    auto *fontAction = studio.findChild<QAction *>("mathFont");
    check(fontAction && fontAction->isEnabled(), "Math font action unavailable");
    const auto computerModern = exportRegion("svg", "svg");
    auto selectFont = [&](const QString &expected, const QString &target) {
        QTimer::singleShot(0, &studio, [&] {
            const auto dialog = studio.findChild<QDialog *>("documentMathFont");
            check(dialog && dialog->isVisible(), "Missing math font dialog");
            auto *preset = dialog->findChild<QComboBox *>("mathFontPreset");
            check(preset && preset->currentData().toString() == expected,
                  "Math font preset does not match document");
            preset->setCurrentIndex(preset->findData(target));
            dialog->accept();
        });
        fontAction->trigger();
        waitIdle(studio);
    };
    selectFont("computerModern", "times");
    const auto times = exportRegion("svg", "svg");
    check(times != computerModern, "Math font does not change output");
    selectFont("times", "computerModern");
    check(exportRegion("svg", "svg") == computerModern, "Default math font not restored");
    selectFont("computerModern", "times");

    const auto native = folder.filePath("scale.gtype");
    std::optional<bool> saved;
    studio.saveFile(native, [&](bool ok) { saved = ok; });
    waitFor([&] { return saved.has_value(); }, "Document scale save timed out");
    check(*saved, "Document scale could not be saved");
    QFile nativeFile(native);
    check(nativeFile.open(QIODevice::ReadOnly), "Cannot read native scale document");
    const auto nativeDocument = QJsonDocument::fromJson(nativeFile.readAll()).object();
    const auto publication = nativeDocument["publication"].toObject();
    check(nativeDocument["mathFont"].toString() == "times",
          "Math font metadata lost during snapshot patch");
    check(publication["modelUnit"].toString() == "cm" && publication["mmPerWorldUnit"].toDouble() == 12.7,
          "Document scale metadata lost during snapshot patch");
    nativeFile.close();
    std::optional<bool> reopened;
    studio.openFile(native, [&](bool ok) { reopened = ok; });
    waitFor([&] { return reopened.has_value(); }, "Document scale reopen timed out");
    check(*reopened, "Document scale could not be reopened");
    check(exportRegion("svg", "svg") == times, "Reopen changed math font output");

    check(editor->toPlainText() == original, "Region export or print modified the source");
}
