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
    qint64 objectId = 0;
    {
        Session session;
        const auto reply = request(session, {{"op", "new"}, {"source",
            "SecretPoint=(0,0)\nSensitiveSegment=segment(SecretPoint,SecretPoint)"}});
        check(reply["ok"].toBool(), "Degenerate diagnostic example not accepted");
        objectId = reply["document"].toObject()["objects"].toObject()["SensitiveSegment"].toObject()["id"].toInteger();
        check(objectId > 0, "Missing stable diagnostic object ID");
        check(request(session, {{"op", "inspect"}})["ok"].toBool(), "Diagnostic inspection failed");
        check(request(session, {{"op", "inspect"}})["ok"].toBool(), "Repeated diagnostic inspection failed");
    }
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
    int occurrences = 0;
    while (!output.atEnd()) {
        const auto bytes = output.readLine();
        check(!bytes.contains("SecretPoint") && !bytes.contains("SensitiveSegment"),
              "Geometry diagnostics leaked drawing names");
        const auto record = QJsonDocument::fromJson(bytes).object();
        if (record["event"] == "geometry.coincident") {
            ++occurrences;
            check(record["objectId"].toInteger() == objectId && record["line"].toInteger() == 2 &&
                  record["session"].toInteger() > 0 && record["request"].toInteger() > 0,
                  "Real engine geometry warning lacks stable numeric metadata");
        }
    }
    check(occurrences == 1, "Repeated inspection duplicated or omitted geometry warning events");
}
