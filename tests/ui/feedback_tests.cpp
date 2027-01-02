#include "test_helpers.h"
#include "inspector.h"

#include <QAction>
#include <QComboBox>
#include <QDialog>
#include <QFile>
#include <QFrame>
#include <QLabel>
#include <QLineEdit>
#include <QLocale>
#include <QPushButton>
#include <QTabWidget>
#include <QTemporaryDir>

namespace {
template<class T> T *named(QObject &owner, const char *name) {
    auto *result = owner.findChild<T *>(name);
    check(result, name);
    return result;
}
void click(QObject &owner, const char *name) {
    auto *button = named<QPushButton>(owner, name);
    check(button->isEnabled(), "Feedback action is disabled");
    button->click();
    QApplication::processEvents();
}
void apply(Studio &studio, SourceEditor *source, const QString &text) {
    source->setPlainText(text);
    source->setFocus();
    ctrlEnter(source);
    waitIdle(studio);
}
}

void checkFeedback() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *inspector = studio.findChild<Inspector *>();
    check(inspector, "Inspector missing");
    auto *source = inspector->source;
    auto *bar = named<QFrame>(studio, "feedbackBar");
    auto *toast = named<QFrame>(studio, "successToast");
    auto *indicator = named<QPushButton>(studio, "diagnosticsButton");
    auto *inlineError = named<QLabel>(studio, "sourceError");
    auto *objectDiagnostic = named<QLabel>(studio, "objectDiagnostic");
    auto *canvas = studio.findChild<Canvas *>();
    const auto beforeSize = canvas->size();
    const bool zh = QLocale().language() == QLocale::Chinese;
    const auto shot = qEnvironmentVariable("GRAPHTYPE_FEEDBACK_SCREENSHOT");
    check(!bar->isVisible() && !toast->isVisible(), "Blank drawing creates notifications");

    // Accepted but mathematically undefined objects have a persistent warning,
    // not an input error or ephemeral toast; no overlay changes the viewport.
    apply(studio, source, "A=(0,0)\nB=(0,0)\ns=segment(A,B)");
    auto *row = objectItem(inspector->objects, "s");
    check(row && !row->icon(3).isNull() && !inspector->objects->isColumnHidden(3),
          "Math diagnostic did not mark the object row");
    check(bar->isVisible() && !inlineError->isVisible() &&
          named<QLabel>(studio, "feedbackIcon")->text() == (zh ? "警告" : "Warning") &&
          canvas->size() == beforeSize,
          "Warning presentation changed the drawing viewport");
    if (!shot.isEmpty())
        check(studio.grab().save(shot + ".warning.png"), "Cannot capture warning");
    click(studio, "diagnosticsButton");
    auto *center = named<QDialog>(studio, "diagnosticsCenter");
    auto *list = named<QTreeWidget>(*center, "diagnosticList");
    check(center->isVisible() && !center->isModal() && list->topLevelItemCount() >= 1,
          "Diagnostics center is not nonmodal or lost its active rows");
    auto rows = list->findItems("s", Qt::MatchExactly, 1);
    check(!rows.isEmpty(), "Structured diagnostic has no object identity");
    list->setCurrentItem(rows.front());
    auto *detail = named<QLabel>(*center, "diagnosticDetail");
    check(detail->text().contains("geometry.coincident") && detail->text().contains(zh ? "两点重合" : "coincide"),
          "Localized diagnostic does not preserve stable log code");
    if (!shot.isEmpty())
        check(center->grab().save(shot + ".center.png"), "Cannot capture center");
    click(*center, "diagnosticLocateSource");
    check(!center->isVisible() && source->textCursor().blockNumber() == 2 &&
          inspector->selectedId() != 0 && objectDiagnostic->isVisible(),
          "Diagnostic navigation failed to select the object and source");
    click(studio, "feedbackDismiss");
    check(!bar->isVisible() && indicator->text().contains("1"),
          "Dismissing math banner should keep the current issue");
    click(studio, "diagnosticsButton");
    check(center->isVisible() && list->topLevelItemCount() >= 1, "Dismissed issue disappeared");
    center->hide();

    // A rejected source draft is inline and navigable. Editing invalidates
    // the old error without deleting the confirmed math diagnostic.
    apply(studio, source, "A=(0,0)\nB=(0,0)\ns=segment(A,Missing)");
    check(!toast->isVisible() && inlineError->isVisible() && inlineError->text().contains("Missing") &&
          source->sourceText().contains("Missing") && studio.isWindowModified(),
          "Rejected source did not retain draft and inline feedback");
    click(*inspector, "locateSourceError");
    check(source->textCursor().blockNumber() == 2, "Structured error line not located");
    if (!shot.isEmpty())
        check(studio.grab().save(shot + ".inline.png"), "Cannot capture inline error");
    source->setPlainText("A=(0,0)\nB=(2,0)\ns=segment(A,B)");
    QApplication::processEvents();
    check(!inlineError->isVisible(), "Editing did not clear stale inline error");
    ctrlEnter(source);
    waitIdle(studio);
    row = objectItem(inspector->objects, "s");
    check(row && row->icon(3).isNull() && inspector->objects->isColumnHidden(3)
          && !bar->isVisible() && indicator->text() == (zh ? "诊断" : "Diagnostics"),
          "Recovered math diagnostics did not disappear");
    check(toast->isVisible(), "Explicit apply success toast missing");
    click(studio, "toastDismiss");
    check(!toast->isVisible(), "Toast dismissal failed");

    QTemporaryDir folder;
    check(folder.isValid(), "Feedback test directory missing");
    const auto native = folder.filePath("feedback.gtype");
    bool done = false, ok = false;
    studio.saveFile(native, [&](bool success) { ok = success; done = true; });
    waitFor([&] { return done; }, "Save feedback timed out");
    waitIdle(studio);
    check(ok && QFile::exists(native) && toast->isVisible() &&
          named<QPushButton>(studio, "toastOpen")->isVisible(),
          "Manual save success/action missing");
    if (!shot.isEmpty())
        check(studio.grab().save(shot + ".success.png"), "Cannot capture success");
    waitFor([&] { return !toast->isVisible(); }, "Success toast did not time out");

    done = false;
    studio.exportFile(native, "svg", [&](bool success) { ok = success; done = true; });
    waitFor([&] { return done; }, "Rejected export timed out");
    waitIdle(studio);
    check(!ok && bar->isVisible() && !toast->isVisible() &&
          named<QLabel>(studio, "feedbackIcon")->text() == (zh ? "错误" : "Error"),
          "Failed export not persistent");
    check(named<QPushButton>(studio, "feedbackRetry")->isVisible(), "Recoverable export failure lacks retry action");
    // A routine tool change must not overwrite the active failure.
    auto *point = named<QAction>(studio, "point");
    point->trigger();
    QApplication::processEvents();
    check(bar->isVisible(), "Routine tool hint hid the unresolved failure");
    const auto svg = folder.filePath("feedback.svg");
    done = false;
    studio.exportFile(svg, "svg", [&](bool success) { ok = success; done = true; });
    waitFor([&] { return done; }, "Retry export timed out");
    waitIdle(studio);
    check(ok && QFile::exists(svg) && !bar->isVisible() && toast->isVisible(),
          "Successful retry did not clear its failure and report success");
    click(studio, "diagnosticsButton");
    auto *mode = named<QComboBox>(*center, "diagnosticMode");
    mode->setCurrentIndex(1);
    check(list->topLevelItemCount() >= 3, "Activity history lost errors/successes");
    auto *search = named<QLineEdit>(*center, "diagnosticSearch");
    search->setText("source.apply");
    check(list->topLevelItemCount() >= 1, "Diagnostic history filter failed");
    search->clear();
    click(*center, "diagnosticClearHistory");
    check(list->topLevelItemCount() == 0, "Clearing recent activity failed");
    center->close();
    QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
    click(studio, "toastDismiss");

    // Actionable errors are keyed individually: successful retry of one
    // operation must not lose another pending error. Recent history dedups.
    auto *feedback = studio.findChild<Feedback *>();
    check(feedback, "Feedback controller missing");
    feedback->post({Feedback::Level::Error, "fixture.first", "first failure"}, true);
    feedback->post({Feedback::Level::Error, "fixture.second", "second failure"}, true);
    feedback->post({Feedback::Level::Success, "fixture.second", "second recovered"});
    QApplication::processEvents();
    check(bar->isVisible() && named<QLabel>(studio, "feedbackMessage")->toolTip().contains("first failure"),
          "An unrelated success incorrectly removed a pending operation");
    click(studio, "feedbackDismiss");
    check(!bar->isVisible(), "Dismissed operation stayed active");
    if (toast->isVisible()) click(studio, "toastDismiss");
    feedback->post({Feedback::Level::Error, "autosave.failed", "recovery failed"}, true);
    check(bar->isVisible(), "Autosave failure not persistent");
    feedback->resolve("autosave.failed");
    check(!bar->isVisible() && !toast->isVisible(), "Autosave recovery not silent");
}
