#include "test_helpers.h"
#include "inspector.h"
#include "document_io.h"
#include "theme.h"

#include <QAction>
#include <QDialog>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFile>
#include <QFileDialog>
#include <QFrame>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QLockFile>
#include <QPushButton>
#include <QScrollArea>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTest>
#include <QTimer>
#include <QToolButton>

namespace {
template<class T> T *named(QObject &owner, const char *name) {
    auto *widget = owner.findChild<T *>(name);
    check(widget != nullptr, name);
    return widget;
}
void show(Studio &studio) {
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
}
QByteArray readFile(const QString &filename) {
    QFile file(filename);
    check(file.open(QIODevice::ReadOnly), "Cannot read closeout file fixture");
    return file.readAll();
}
void apply(Studio &studio, const QString &text) {
    auto *source = studio.findChild<SourceEditor *>();
    studio.findChild<QTabWidget *>()->setCurrentIndex(1);
    source->setPlainText(text);
    source->setFocus();
    ctrlEnter(source);
    waitIdle(studio);
}
void run(Studio &studio, const char *name) {
    auto *action = named<QAction>(studio, name);
    check(action->isEnabled(), name);
    action->trigger();
    waitIdle(studio);
}
void save(Studio &studio, const QString &path) {
    std::optional<bool> saved;
    studio.saveFile(path, [&](bool ok) { saved = ok; });
    waitFor([&] { return saved.has_value(); }, "Save fixture timed out");
    waitIdle(studio);
    check(*saved, "Save fixture failed");
}
void choose(Studio &studio, const QString &path, bool &opened, bool cancel = false) {
    QTimer::singleShot(0, &studio, [path, &opened, cancel] {
        auto *dialog = qobject_cast<QFileDialog *>(QApplication::activeModalWidget());
        check(dialog && dialog->objectName() == "nativeSaveDialog", "Save As retry did not reopen the location dialog");
        opened = true;
        if (cancel) {
            dialog->reject();
            return;
        }
        dialog->selectFile(path);
        auto *buttons = dialog->findChild<QDialogButtonBox *>();
        check(buttons && buttons->button(QDialogButtonBox::Save), "Native save button missing");
        buttons->button(QDialogButtonBox::Save)->click();
    });
}
void checkSaveAsRetry() {
    Studio studio;
    show(studio);
    QTemporaryDir folder;
    check(folder.isValid(), "No temporary folder for Save As regression");
    const auto a = folder.filePath("A.gtype"), b = folder.filePath("B.gtype");
    apply(studio, "A=(0,0)\nB=(3,1)\ns=segment(A,B)");
    save(studio, a);
    const auto original = readFile(a);
    const QString changed = "A=(1,0)\nB=(3,1)\ns=segment(A,B)";
    apply(studio, changed);
    auto *retry = named<QPushButton>(studio, "feedbackRetry");
    QLockFile lock(DocumentIo::canonicalTarget(b) + ".graphtype-save.lock");
    check(lock.tryLock(0), "Could not acquire the isolated Save As destination lock");
    bool opened = false;
    choose(studio, b, opened);
    run(studio, "saveAs");
    check(opened && retry->isVisible() && studio.isWindowModified() && !QFile::exists(b) &&
          readFile(a) == original, "Save As failure changed original or lost retry");
    lock.unlock();
    opened = false;
    choose(studio, b, opened, true);
    retry->click();
    waitIdle(studio);
    check(opened && retry->isVisible() && studio.isWindowModified() && readFile(a) == original,
          "Cancelling Save As retry modified the original");
    opened = false;
    choose(studio, a, opened);
    retry->click();
    waitIdle(studio);
    check(opened && retry->isVisible() && studio.isWindowModified() && readFile(a) == original,
          "Save As retry accepted the protected original destination");
    opened = false;
    choose(studio, b, opened);
    retry->click();
    waitIdle(studio);
    check(opened && readFile(a) == original && QJsonDocument::fromJson(readFile(b))["source"] == changed &&
          !studio.isWindowModified(), "Save As retry overwrote A or did not create B");
    // Ordinary Save still retries in place, not as a different-file operation.
    const auto before = readFile(b);
    apply(studio, "A=(2,0)\nB=(3,1)\ns=segment(A,B)");
    QLockFile bLock(DocumentIo::canonicalTarget(b) + ".graphtype-save.lock");
    check(bLock.tryLock(0), "Could not lock current drawing");
    run(studio, "save");
    check(retry->isVisible() && studio.isWindowModified() && readFile(b) == before,
          "Failed normal Save wrote despite lock");
    bLock.unlock();
    retry->click();
    waitIdle(studio);
    check(!studio.isWindowModified() && readFile(b) != before && readFile(a) == original,
          "Normal Save retry did not retain its current-file intent");
}
void checkDiagnosticsAndTools() {
    Studio studio;
    show(studio);
    const QString invalid = "A=(0,0)\nB=(0,0)\ns=segment(A,B)\nd=measure(s)\nC=(3,2)";
    apply(studio, invalid);
    auto *canvas = studio.findChild<Canvas *>();
    auto *notice = named<QLabel>(studio, "notice");
    auto *diagnostic = named<QPushButton>(studio, "diagnosticsButton");
    named<QPushButton>(studio, "feedbackDismiss")->click();
    run(studio, "circle");
    Session reference;
    const auto frame = request(reference, {{"op", "new"}, {"source", invalid}});
    const auto center = location(*canvas, points(frame)["C"]);
    mouse(canvas, QEvent::MouseButtonPress, center);
    mouse(canvas, QEvent::MouseButtonRelease, center);
    waitIdle(studio);
    check(notice->text() == canvas->instruction() && notice->text().contains("Esc") &&
          !notice->text().contains("s:"), "Unrelated geometry warning covered the next construction step");
    run(studio, "select");
    run(studio, "export");
    check(diagnostic->text() != QCoreApplication::translate("Feedback", "Diagnostics") && named<QFrame>(studio, "feedbackBar")->isVisible(),
          "Blocked export did not present the current drawing issue");
    apply(studio, QString(invalid).replace("B=(0,0)", "B=(4,0)"));
    const bool zh = QLocale().language() == QLocale::Chinese;
    check(diagnostic->text() == (zh ? QStringLiteral("\u8bca\u65ad") : QStringLiteral("Diagnostics")) &&
          !named<QFrame>(studio, "feedbackBar")->isVisible(), "Obsolete publication failure remained current");
    diagnostic->click();
    auto *centerDialog = named<QDialog>(studio, "diagnosticsCenter");
    auto *scope = named<QComboBox>(*centerDialog, "diagnosticMode");
    auto *list = named<QTreeWidget>(*centerDialog, "diagnosticList");
    check(list->topLevelItemCount() == 0, "Repaired drawing contains current diagnostics");
    scope->setCurrentIndex(1);
    named<QLineEdit>(*centerDialog, "diagnosticSearch")->setText("publication.blocked");
    check(list->topLevelItemCount() >= 1, "Resolved publication attempt missing from history");
    centerDialog->hide();
}
void checkCompact() {
    Studio studio;
    show(studio);
    QFile example(":/examples/geometry_numeric.txt");
    check(example.open(QIODevice::ReadOnly), "Compact fixture not embedded");
    apply(studio, QString::fromUtf8(example.readAll()));
    if (named<QFrame>(studio, "successToast")->isVisible()) named<QPushButton>(studio, "toastDismiss")->click();
    auto *inspector = studio.findChild<Inspector *>();
    auto *source = inspector->source;
    auto *tabs = studio.findChild<QTabWidget *>();
    auto *rail = named<QScrollArea>(studio, "toolRail");
    auto *properties = named<QScrollArea>(studio, "propertyScroll");
    auto *circle = named<QToolButton>(studio, "circle");
    const auto shot = qEnvironmentVariable("GRAPHTYPE_CLOSEOUT_SCREENSHOT");
    auto select = [&](const QString &name) {
        tabs->setCurrentIndex(0);
        auto *item = objectItem(inspector->objects, name);
        item->parent()->setExpanded(true);
        inspector->select(item->data(0, Qt::UserRole).toLongLong());
        QApplication::processEvents();
    };
    auto fixture = [&](QSize size, bool compact, int minEditor) {
        studio.resize(size);
        QTest::qWait(100);
        select("g");
        run(studio, "fitView");
        select("g");
        QTest::qWait(100);
        qInfo("Compact requested %dx%d actual %dx%d, sidebar %d, property %d (max %d)", size.width(), size.height(), studio.width(), studio.height(), inspector->height(), properties->height(), properties->maximumHeight());
        if (!shot.isEmpty()) check(studio.grab().save(shot + QString(".%1-objects.png").arg(size.width())), "Compact objects screenshot failed");
        check(studio.size() == size && inspector->selectedNames() == QStringList{"g"} && properties->isVisible() && properties->height() <= inspector->height() * 45 / 100 + 1,
              "Property pane forced window growth or monopolized sidebar");
        qInfo("Compact %dx%d: sidebar %d, property %d, tree %d, rail %d", size.width(), size.height(), inspector->height(), properties->height(), inspector->objects->viewport()->height(), circle->height());
        check(inspector->objects->viewport()->height() >= minEditor,
              "Object tree viewport too small for current window");
        check(circle->height() >= circle->sizeHint().height() - 1 &&
              circle->toolButtonStyle() == (compact ? Qt::ToolButtonIconOnly : Qt::ToolButtonTextUnderIcon),
              "Tool rail clipped a label or did not switch compact modes");
        check(!circle->accessibleName().isEmpty() && !circle->toolTip().isEmpty() &&
              rail->viewport()->rect().contains(rail->viewport()->mapFromGlobal(circle->mapToGlobal(circle->rect().bottomRight()))),
              "Compact circle control inaccessible or clipped");
        tabs->setCurrentIndex(1);
        source->setFocus();
        QApplication::processEvents();
        qInfo("Compact %dx%d: editor %d, property %d, rail %d", size.width(), size.height(), source->viewport()->height(),
              properties->height(), circle->height());
        check(source->viewport()->height() >= minEditor, "Source editor viewport too small");
        if (!shot.isEmpty()) check(studio.grab().save(shot + QString(".%1-source.png").arg(size.width())), "Compact source screenshot failed");
    };
    fixture({800,600}, true, 190);
    fixture({1024,768}, false, 240);
    fixture({1200,800}, false, 250);
    studio.resize(800,600);
    QApplication::processEvents();
    select("t");
    auto *exact = named<QLineEdit>(studio, "sliderExact");
    auto *bounds = named<QLabel>(studio, "sliderBounds");
    const auto value = exact->text(), hint = bounds->text(), original = source->sourceText();
    exact->setText("2.8");
    named<QPushButton>(studio, "sliderApply")->click();
    waitIdle(studio);
    check(exact->property("tone").toString() == "error" && bounds->property("tone").toString() == "error" &&
          bounds->text() != hint && !bounds->text().isEmpty() && source->sourceText() == original,
          "Out-of-range slider lacks visible text or committed an invalid value");
    properties->ensureWidgetVisible(exact);
    if (!shot.isEmpty()) check(studio.grab().save(shot + ".slider.png"), "Slider error screenshot failed");
    exact->setFocus();
    QTest::keyClick(exact, Qt::Key_Escape);
    check(exact->text() == value && bounds->text() == hint && source->sourceText() == original,
          "Escape did not restore the slider's confirmed value");
    // Appearance changes are independent of the compact workspace budget.
    Theme::controller().setMode(Theme::Mode::Dark, false);
    select("g");
    tabs->setCurrentIndex(1);
    QTest::qWait(100);
    check(source->viewport()->height() >= 190, "Dark mode reduced compact editor space");
    if (!shot.isEmpty()) check(studio.grab().save(shot + ".800-dark.png"), "Compact dark screenshot failed");
    Theme::controller().setMode(Theme::Mode::Light, false);
}
}

void checkReviewCloseout() {
    qInfo("Review closeout: Save As retry");
    checkSaveAsRetry();
    qInfo("Review closeout: diagnostic lifecycle and construction guidance");
    checkDiagnosticsAndTools();
    qInfo("Review closeout: compact layout and input feedback");
    checkCompact();
}
