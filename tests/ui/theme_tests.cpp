#include "test_helpers.h"
#include "theme.h"
#include "inspector.h"
#include "icons/icons.h"
#include "math_preview.h"
#include "print_preview.h"

#include <QAction>
#include <QDialog>
#include <QComboBox>
#include <QDoubleSpinBox>
#include <QGraphicsView>
#include <QFile>
#include <QLabel>
#include <QLineEdit>
#include <QMenu>
#include <QMessageBox>
#include <QAbstractButton>
#include <QPrintPreviewWidget>
#include <QPushButton>
#include <QSettings>
#include <QStyleHints>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTextBlock>
#include <QTextLayout>
#include <QTimer>
#include <cmath>

namespace {
class CountingEngine final : public Engine {
public:
    CountingEngine() : real(makeEngine()) {
        connect(real.get(), &Engine::reply, this, &Engine::reply);
        connect(real.get(), &Engine::lost, this, &Engine::lost);
    }
    void send(quint64 generation, quint64 ticket, const QJsonObject &command) override {
        ++sent;
        real->send(generation, ticket, command);
    }
    int sent = 0;
private:
    std::unique_ptr<Engine> real;
};

template<class T> T *named(QObject &owner, const char *id) {
    auto *result = owner.findChild<T *>(id);
    check(result != nullptr, id);
    return result;
}

QByteArray bytes(const QString &path) {
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Theme fixture file unreadable");
    return file.readAll();
}

double luminance(const QColor &c) {
    auto linear = [](double x) { return x <= .04045 ? x / 12.92 : std::pow((x + .055) / 1.055, 2.4); };
    return .2126 * linear(c.redF()) + .7152 * linear(c.greenF()) + .0722 * linear(c.blueF());
}
double contrast(const QColor &a, const QColor &b) {
    const double x = luminance(a), y = luminance(b);
    return (qMax(x, y) + .05) / (qMin(x, y) + .05);
}
void checkContrast() {
    const auto &c = Theme::colors();
    for (const auto color : {c.text, c.muted, c.subtle, c.buttonText, c.accentText, c.codeText,
                            c.codeString, c.codeFunction, c.codeNumber, c.codeComment})
        check(contrast(color, c.surface) >= 4.5, "Theme foreground lacks contrast");
    check(contrast(c.errorText, c.errorBg) >= 4.5 && contrast(c.warningText, c.warningBg) >= 4.5 &&
          contrast(c.successText, c.successBg) >= 4.5 && contrast(c.onPrimary, c.primary) >= 4.5 &&
          contrast(c.selectionText, c.selection) >= 4.5 && contrast(c.accent, c.surface) >= 3.,
          "Theme status/selection/focus colors lack contrast");
}
QColor syntaxColor(const QTextBlock &block) {
    for (const auto &item : block.layout()->formats())
        if (item.format.foreground().style() != Qt::NoBrush)
            return item.format.foreground().color();
    return {};
}
}

void checkTheme() {
    qInfo("Theme fixture: start");
    auto &theme = Theme::controller();
    theme.setMode(Theme::Mode::Light, false);
    checkContrast();
    auto backend = std::make_unique<CountingEngine>();
    auto *engine = backend.get();
    Studio studio(std::move(backend));
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *inspector = studio.findChild<Inspector *>();
    auto *source = inspector->source;
    auto *canvas = studio.findChild<Canvas *>();
    auto *tabs = studio.findChild<QTabWidget *>();
    auto *appearance = named<QPushButton>(studio, "appearance");
    auto *dark = named<QAction>(studio, "theme-dark");
    auto *light = named<QAction>(studio, "theme-light");
    auto *system = named<QAction>(studio, "theme-system");
    const bool zh = QLocale().language() == QLocale::Chinese;
    check(appearance->menu() && dark->text() == (zh ? QStringLiteral("\u6df1\u8272") : QStringLiteral("Dark")) &&
          light->isChecked(), "Appearance menu not localized or checked");
    QTimer watchdog;
    watchdog.setSingleShot(true);
    QObject::connect(&watchdog, &QTimer::timeout, &studio, [] { qFatal("Theme fixture timed out"); });
    watchdog.start(60000);
    const auto shot = qEnvironmentVariable("GRAPHTYPE_THEME_SCREENSHOT");
    const QString drawing = "# Core\nA=(0,0)\nB=(4,2)\ns=segment(A,B)\n\n# Notes\nt=text(A,\"Paper $x^2$\")";
    tabs->setCurrentIndex(1);
    source->setPlainText(drawing);
    source->setFocus();
    ctrlEnter(source);
    waitIdle(studio);
    check(objectCount(inspector->objects) == 4, "Theme fixture not accepted");
    QTemporaryDir folder;
    check(folder.isValid(), "Theme fixture temporary directory unavailable");
    auto save = [&](const QString &path) {
        std::optional<bool> success;
        studio.saveFile(path, [&](bool ok) { success = ok; });
        waitFor([&] { return success.has_value(); }, "Theme fixture save timed out");
        waitIdle(studio);
        check(*success, "Theme fixture save failed");
        return bytes(path);
    };
    qInfo("Theme fixture: save");
    const auto native = save(folder.filePath("drawing.gtype"));
    auto exportFiles = [&](const QString &prefix) {
        QMap<QString, QByteArray> result;
        for (const QString format : {"svg", "svg-text", "svg-embedded", "pdf", "emf", "tikz"}) {
            const auto path = folder.filePath(prefix + "-" + format + "." +
                (format.startsWith("svg") ? "svg" : format == "tikz" ? "tex" : format));
            std::optional<bool> success;
            if (format == "svg-embedded") {
                QTimer::singleShot(0, &studio, [] {
                    auto *box = qobject_cast<QMessageBox *>(QApplication::activeModalWidget());
                    check(box && box->objectName() == "embedFontsConfirmation", "Missing embedded font confirmation");
                    for (auto *button : box->buttons())
                        if (box->buttonRole(button) == QMessageBox::AcceptRole) {
                            button->click();
                            return;
                        }
                    qFatal("Missing embed button");
                });
            }
            studio.exportFile(path, format, [&](bool ok) { success = ok; });
            waitFor([&] { return success.has_value(); }, "Theme export timed out");
            waitIdle(studio);
            check(*success, "Theme export unsuccessful");
            result.insert(format, bytes(path));
        }
        return result;
    };
    qInfo("Theme fixture: baseline exports");
    const auto beforeExports = exportFiles("light");
    auto *row = objectItem(inspector->objects, "s");
    inspector->select(row->data(0, Qt::UserRole).toLongLong());
    tabs->setCurrentIndex(1);
    source->foldAll();
    QApplication::processEvents();
    const auto fold = source->document()->findBlockByNumber(1).isVisible();
    const auto caret = source->textCursor();
    const auto selected = inspector->selectedIds();
    const auto view = canvas->visibleBounds();
    const auto beforeCanvas = canvas->grab().toImage();
    const auto lightGlyph = appearance->icon().pixmap(24).toImage();
    const auto retinaGlyph = appearance->icon().pixmap(QSize(24, 24), 2.);
    check(retinaGlyph.size() == QSize(48, 48) && qFuzzyCompare(retinaGlyph.devicePixelRatio(), 2.),
          "Themed icon lost high-DPI pixel density");
    const auto beforeSyntax = syntaxColor(source->document()->firstBlock());
    const auto requestCount = engine->sent;
    qInfo("Theme fixture: dark switch");
    dark->trigger();
    QApplication::processEvents();
    check(theme.dark() && theme.mode() == Theme::Mode::Dark && dark->isChecked() &&
          QSettings().value("workspace/theme").toString() == "dark", "Dark mode did not apply and persist");
    checkContrast();
    check(qApp->palette().color(QPalette::Base) == Theme::colors().surface &&
          appearance->icon().pixmap(24).toImage() != lightGlyph, "Dark palette or icon cache stayed light");
    check(source->document()->firstBlock().layout() && syntaxColor(source->document()->firstBlock()) != beforeSyntax,
          "Source highlighter did not follow theme");
    check(source->sourceText() == drawing && source->document()->findBlockByNumber(1).isVisible() == fold &&
          source->textCursor().position() == caret.position() &&
          source->textCursor().anchor() == caret.anchor() && inspector->selectedIds() == selected &&
          !studio.isWindowModified() && engine->sent == requestCount && canvas->visibleBounds() == view,
          "Appearance switching changed selection, folding, saved drawing, or IPC");
    check(canvas->grab().toImage() == beforeCanvas, "The free drawing canvas was recolored by UI theme");
    if (named<QFrame>(studio, "successToast")->isVisible()) named<QPushButton>(studio, "toastDismiss")->click();
    if (!shot.isEmpty()) {
        check(studio.grab().save(shot + ".folded.png"), "Dark folded screenshot failed");
        source->unfoldAll();
        QApplication::processEvents();
        check(studio.grab().save(shot + ".source.png"), "Dark source screenshot failed");
        appearance->menu()->popup(appearance->mapToGlobal(QPoint(0, appearance->height())));
        QApplication::processEvents();
        check(appearance->menu()->grab().save(shot + ".menu.png"), "Dark menu screenshot failed");
        appearance->menu()->hide();
    }
    qInfo("Theme fixture: dark outputs");
    check(exportFiles("dark") == beforeExports && save(folder.filePath("drawing.gtype")) == native,
          "Dark mode changed native storage or publication bytes");
    tabs->setCurrentIndex(0);
    if (!shot.isEmpty()) check(studio.grab().save(shot + ".objects.png"), "Dark object screenshot failed");
    canvas->setPaperPreview(true);
    QApplication::processEvents();
    const auto paperImage = canvas->grab().toImage();
    bool deskPixel = false, paperPixel = false;
    for (int y = 0; y < paperImage.height(); y += 8)
        for (int x = 0; x < paperImage.width(); x += 8) {
            const auto pixel = paperImage.pixelColor(x, y);
            deskPixel |= pixel == Theme::colors().desk;
            paperPixel |= pixel == QColor(Qt::white);
        }
    check(deskPixel && paperPixel, "Paper preview lacks a dark desk or white page");
    if (!shot.isEmpty()) check(studio.grab().save(shot + ".paper.png"), "Dark paper screenshot failed");
    canvas->setPaperPreview(false);
    QApplication::processEvents();

    qInfo("Theme fixture: diagnostics");
    // Actual diagnostic center and feedback overlay remain readable in the dark palette.
    auto *feedback = studio.findChild<Feedback *>();
    std::optional<bool> rejected;
    studio.exportFile(folder.filePath("drawing.gtype"), "svg", [&](bool ok) { rejected = ok; });
    waitFor([&] { return rejected.has_value(); }, "Unsafe export rejection timed out");
    check(rejected == false && bytes(folder.filePath("drawing.gtype")) == native,
          "Diagnostic fixture did not reject the protected native path");
    named<QPushButton>(studio, "diagnosticsButton")->click();
    auto *center = named<QDialog>(studio, "diagnosticsCenter");
    check(center->isVisible(), "Dark diagnostic center unavailable");
    if (!shot.isEmpty()) {
        check(center->grab().save(shot + ".diagnostics.png"), "Dark diagnostics screenshot failed");
        check(studio.grab().save(shot + ".warning.png"), "Dark feedback screenshot failed");
    }
    center->hide();
    feedback->resolve("publication.export");

    // Print preview and native MathPreview are explicitly paper/ink, not UI color.
    qInfo("Theme fixture: math preview");
    auto *math = named<QAction>(studio, "math");
    math->trigger();
    auto *dialog = named<QDialog>(studio, "mathDialog");
    named<QTabWidget>(*dialog, "mathTabs")->setCurrentIndex(7);
    named<QLineEdit>(*dialog, "functionName")->setText("F");
    named<QLineEdit>(*dialog, "functionExpression")->setText("sin(x)+1");
    auto *preview = dynamic_cast<MathPreview *>(named<QLabel>(*dialog, "functionMathPreview"));
    check(preview, "Math preview absent");
    waitFor([&] { return preview->pathCount() > 0; }, "Dark math preview timed out");
    const auto darkMath = preview->grab().toImage();
    check(darkMath.pixelColor(2, 2).lightness() > 240, "Math ink no longer rests on white paper");
    const auto token = preview->token();
    if (!shot.isEmpty()) check(dialog->grab().save(shot + ".math.png"), "Dark math screenshot failed");
    theme.setMode(Theme::Mode::Light, false);
    QApplication::processEvents();
    check(preview->token() == token && preview->grab().toImage() == darkMath,
          "Theme switch re-rendered or recolored actual math preview");
    dialog->reject();
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    theme.setMode(Theme::Mode::Dark, false);
    qInfo("Theme fixture: print preview");
    bool printed = false;
    QTimer::singleShot(0, &studio, [&] {
        auto *modal = qobject_cast<QDialog *>(QApplication::activeModalWidget());
        check(modal && modal->objectName() == "printPreviewDialog", "Print preview not opened in dark theme");
        auto *paper = named<QPrintPreviewWidget>(*modal, "printPreview");
        check(paper->pageCount() > 0, "Dark print preview missing paper");
        if (!shot.isEmpty()) check(modal->grab().save(shot + ".print.png"), "Dark print screenshot failed");
        auto *print = qobject_cast<PrintPreview *>(modal);
        check(print && print->canPrint(), "Dark print preview unavailable");
        const auto width = print->drawingWidth();
        const auto status = named<QLabel>(*modal, "printStatus")->text();
        const auto orientation = named<QComboBox>(*modal, "printOrientation")->currentIndex();
        const auto size = named<QComboBox>(*modal, "printPaper")->currentIndex();
        paper->zoomIn();
        const auto zoom = paper->zoomFactor();
        theme.setMode(Theme::Mode::Light, false);
        QApplication::processEvents();
        check(paper->pageCount() > 0 && print->canPrint() && print->drawingWidth() == width &&
              status == named<QLabel>(*modal, "printStatus")->text() &&
              orientation == named<QComboBox>(*modal, "printOrientation")->currentIndex() &&
              size == named<QComboBox>(*modal, "printPaper")->currentIndex(),
              "Theme changed physical print geometry");
        check(std::abs(paper->zoomFactor() - zoom) < 1e-8, "Theme changed manual print zoom");
        printed = true;
        modal->reject();
    });
    named<QAction>(studio, "print")->trigger();
    check(printed, "Print preview theme fixture missing");
    waitIdle(studio);

    qInfo("Theme fixture: draft and system appearance");
    // Keep a draft and its source undo untouched while following platform appearance.
    tabs->setCurrentIndex(1);
    source->unfoldAll();
    source->appendPlainText("invalid = (");
    QApplication::processEvents();
    const auto draft = source->sourceText();
    const bool undo = source->document()->isUndoAvailable();
    const int position = source->textCursor().position();
    const auto beforeDraft = engine->sent;
    system->trigger();
    QApplication::processEvents();
    check(theme.mode() == Theme::Mode::System && system->isChecked() &&
          QSettings().value("workspace/theme").toString() == "system", "Follow-system preference not persisted");
    // Simulate a scheme change for this application, without changing OS settings.
    qApp->styleHints()->setColorScheme(Qt::ColorScheme::Dark);
    QApplication::processEvents();
    check(theme.dark() == (qApp->styleHints()->colorScheme() == Qt::ColorScheme::Dark),
          "System appearance notification did not update effective theme");
    qApp->styleHints()->setColorScheme(Qt::ColorScheme::Light);
    QApplication::processEvents();
    check(theme.dark() == (qApp->styleHints()->colorScheme() == Qt::ColorScheme::Dark),
          "System appearance did not refresh on repeated notification");
    light->trigger();
    QApplication::processEvents();
    check(!theme.dark() && light->isChecked() && appearance->icon().pixmap(24).toImage() == lightGlyph &&
          QSettings().value("workspace/theme").toString() == "light", "Light transition or icon restoration failed");
    check(source->sourceText() == draft && source->textCursor().position() == position &&
          source->document()->isUndoAvailable() == undo && studio.isWindowModified() &&
          inspector->hasDraft() && engine->sent == beforeDraft, "Theme switching changed pending source or its undo");
    source->undo();
    check(source->sourceText() == drawing, "Draft undo after theme switching did not restore source");
}
