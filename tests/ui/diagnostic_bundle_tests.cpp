#include "test_helpers.h"
#include "diagnostics.h"

#include <QAction>
#include <QDialogButtonBox>
#include <QFile>
#include <QFileDialog>
#include <QJsonDocument>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTimer>

void checkDiagnosticBundle() {
    QTemporaryDir folder;
    check(folder.isValid(), "Missing diagnostic test directory");
    Diagnostics::start(folder.filePath("logs"));
    Diagnostics::event("test.desktop_bundle", "info", 9, 2, 3, 4);
    Diagnostics::stop();

    Studio studio;
    studio.show();
    waitIdle(studio);
    auto *action = studio.findChild<QAction *>("exportLogs");
    auto *open = studio.findChild<QAction *>("openLogs");
    check(action && action->isEnabled() && open, "Missing diagnostic menu actions");
    const auto filename = folder.filePath("diagnostics.jsonl");
    QTimer chooser;
    QObject::connect(&chooser, &QTimer::timeout, &studio, [&] {
        auto *dialog = studio.findChild<QFileDialog *>();
        if (!dialog || !dialog->isVisible())
            return;
        auto *name = dialog->findChild<QLineEdit *>("fileNameEdit");
        auto *buttons = dialog->findChild<QDialogButtonBox *>();
        check(name && buttons && buttons->button(QDialogButtonBox::Save), "Missing diagnostic file dialog controls");
        dialog->setDirectory(folder.path());
        name->setText("diagnostics.jsonl");
        chooser.stop();
        buttons->button(QDialogButtonBox::Save)->click();
    });
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &studio, [] { qFatal("Diagnostic export dialog timed out"); });
    timeout.start(10000);
    chooser.start(20);
    action->trigger();
    timeout.stop();
    chooser.stop();
    QFile output(filename);
    check(output.open(QIODevice::ReadOnly), "Diagnostic bundle not written through Studio");
    const auto row = QJsonDocument::fromJson(output.readLine()).object();
    check(row["event"] == "test.desktop_bundle" && row["session"].toInteger() == 9 &&
          row["revision"].toInteger() == 4 && !row.contains("source") && !row.contains("path"),
          "Studio diagnostic bundle lost numeric context or contained sensitive fields");
}
