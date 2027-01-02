#include "test_helpers.h"
#include "editor/source_editor.h"
#include <QCheckBox>

#include <QAction>
#include <QDialog>
#include <QLabel>
#include <QMenu>
#include <QPushButton>
#include <QSettings>
#include <QTabWidget>
#include <QTemporaryDir>
#include <QTextBlock>

void checkLanguageSwitch() {
    // Store test preferences independently of the user's actual settings.
    QTemporaryDir folder;
    check(folder.isValid(), "Missing temporary language settings");
    const auto oldFormat = QSettings::defaultFormat();
    QSettings::setDefaultFormat(QSettings::IniFormat);
    const auto oldOrganization = qApp->organizationName();
    qApp->setOrganizationName("GraphTypeLanguageTest");
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());
    const auto original = QString::fromUtf8(qgetenv("GRAPHTYPE_LANGUAGE"));
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.show();
    waitIdle(studio);
    auto *editor = studio.findChild<SourceEditor *>();
    auto *menu = studio.findChild<QPushButton *>("language")->menu();
    auto *tabs = studio.findChild<QTabWidget *>();
    tabs->setCurrentIndex(1);
    editor->setFocus();
    editor->setPlainText("# First\nA=(0,0)\ns=segment(A,A)\n\n# Second\nB=(3,0)\nC=(4,0)");
    ctrlEnter(editor);
    waitIdle(studio);
    tabs->setCurrentIndex(1);
    editor->foldAll();
    const auto source = editor->toPlainText();
    auto *wrap = studio.findChild<QCheckBox *>("wrapSource");
    check(wrap != nullptr, "Visual-wrap checkbox missing");
    wrap->setChecked(false);

    auto switchTo = [&](const QString &code) {
        for (auto *action : menu->actions())
            if (action->data().toString() == code) {
                action->trigger();
                waitIdle(studio);
                check(QString::fromUtf8(qgetenv("GRAPHTYPE_LANGUAGE")) == code,
                      "Application did not switch language");
                return;
            }
        qFatal("Missing language command");
    };
    auto *undo = studio.findChild<QAction *>("undo");
    auto *notice = studio.findChild<QLabel *>("notice");
    check(undo->isEnabled(), "Drawing history missing before switching");
    switchTo("zh_CN");
    check(studio.findChild<QAction *>("new")->text() == "新建" && tabs->tabText(1) == "源码",
          "Persistent Qt commands and tabs did not switch");
    check(notice->text() == studio.findChild<Canvas *>()->instruction(), "Status lost its operation guidance");
    studio.findChild<QPushButton *>("diagnosticsButton")->click();
    auto *center = studio.findChild<QDialog *>("diagnosticsCenter");
    auto *rows = center ? center->findChild<QTreeWidget *>("diagnosticList") : nullptr;
    check(center && rows && rows->topLevelItemCount() > 0 &&
          rows->topLevelItem(0)->text(3).contains("两点重合"),
          "Existing warning did not switch in the diagnostic center");
    center->hide();
    editor->setFocus();
    check(wrap->text() == "自动换行" && !wrap->isChecked() && !editor->visualWrap(),
          "Chinese wrap preference label or checked state was lost");

    check(editor->toPlainText() == source && !editor->document()->findBlockByNumber(1).isVisible()
              && undo->isEnabled(), "Language switch changed source, fold or history");
    editor->appendPlainText("X=invalid");
    const auto draft = editor->toPlainText();
    switchTo("en");
    check(studio.findChild<QAction *>("new")->text() == "New" && tabs->tabText(1) == "Source",
          "Switch back to English failed");
    check(wrap->text() == "Wrap" && !wrap->isChecked() && !editor->visualWrap(),
          "English wrap preference label or checked state was lost");

    check(editor->toPlainText() == draft && studio.isWindowModified(),
          "Unapplied source was lost or committed");
    ctrlEnter(editor);
    waitIdle(studio);
    check(notice->text().startsWith("Line "), "Future engine errors did not switch");
    const auto englishError = studio.findChild<QLabel *>("sourceError")->text();
    const auto draftCursor = editor->textCursor().position();
    switchTo("zh_CN");
    check(studio.findChild<QLabel *>("sourceError")->text() != englishError &&
          studio.findChild<QLabel *>("sourceError")->text().contains("行") &&
          editor->sourceText() == draft && editor->textCursor().position() == draftCursor &&
          editor->document()->isUndoAvailable() && studio.isWindowModified(),
          "Rejected draft localization changed source, caret or undo state");
    switchTo("en");
    check(studio.findChild<QLabel *>("sourceError")->text() == englishError,
          "Switching back did not recover the original diagnostic language");
    studio.findChild<QAction *>("restore")->trigger();
    waitIdle(studio);
    check(editor->toPlainText() == source && undo->isEnabled(), "Undo history lost after language switch");
    wrap->setChecked(true);
    switchTo(original);
    qApp->setOrganizationName(oldOrganization);
    QSettings::setDefaultFormat(oldFormat);
}
