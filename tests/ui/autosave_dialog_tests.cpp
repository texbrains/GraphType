#include "test_helpers.h"

#include <QAction>
#include <QComboBox>
#include <QDialog>
#include <QFile>
#include <QJsonDocument>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTimer>
#include <QUuid>

namespace {
void writeBytes(const QString &path, const QByteArray &bytes) {
    QFile file(path);
    check(file.open(QIODevice::WriteOnly) && file.write(bytes) == bytes.size(),
          "Could not write isolated recovery fixture");
}

QByteArray readBytes(const QString &path) {
    QFile file(path);
    check(file.open(QIODevice::ReadOnly), "Could not read isolated recovery fixture");
    return file.readAll();
}

QJsonObject drawing(const QString &source) {
    return {{"source", source}, {"objects", QJsonObject{{"A", QJsonObject{{"id", 7}, {"color", "#1256ab"}}}}}};
}

bool save(Studio &studio, const QString &path) {
    std::optional<bool> done;
    studio.saveFile(path, [&](bool ok) { done = ok; });
    waitFor([&] { return done.has_value(); }, "Save did not complete");
    return *done;
}
}

void checkAutosaveDialog() {
    QTemporaryDir dir;
    check(dir.isValid(), "No isolated recovery directory");
    const auto original = dir.filePath("original.gtype");
    const auto initial = QJsonDocument(drawing("A=(0,0)")).toJson();
    writeBytes(original, initial);
    const auto recovered = drawing("A=(1,2)");
    const auto draft = QString("A=(1,2)\nB=(");
    const auto good = dir.filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + ".autosave");
    const auto bad = dir.filePath(QUuid::createUuid().toString(QUuid::WithoutBraces) + ".autosave");

    Studio studio;
    studio.start(dir.path(), original);
    studio.show();
    auto *source = studio.findChild<QPlainTextEdit *>();
    auto *recover = studio.findChild<QAction *>("recover");
    waitFor([&] { return studio.idle() && source->toPlainText() == "A=(0,0)" && recover->isEnabled(); },
            "Could not open the original before recovery");
    writeBytes(good, QJsonDocument(QJsonObject{{"document", recovered}, {"origin", original}, {"draft", draft}}).toJson());
    writeBytes(bad, "{broken");

    QTimer probe;
    bool checkedBad = false;
    bool checkedGood = false;
    bool switched = false;
    QObject::connect(&probe, &QTimer::timeout, &studio, [&] {
        auto *dialog = studio.findChild<QDialog *>("recoveryDialog");
        if (!dialog || !dialog->isVisible())
            return;
        auto *list = dialog->findChild<QComboBox *>("recoveryList");
        auto *restore = dialog->findChild<QPushButton *>("recoverCopy");
        auto *preview = dialog->findChild<QPlainTextEdit *>("recoverySource");
        if (!list->isEnabled())
            return;
        check(list->count() == 2, "Recovery did not offer both isolated copies");
        if (preview->toPlainText().isEmpty()) {
            check(!restore->isEnabled(), "Corrupt recovery was incorrectly actionable");
            checkedBad = true;
        } else {
            check(preview->toPlainText() == draft && restore->isEnabled(), "Valid recovery preview lost the draft");
            checkedGood = true;
        }
        if (!switched) {
            list->setCurrentIndex(1 - list->currentIndex());
            switched = true;
            return;
        }
        if (checkedGood && checkedBad && !restore->isEnabled()) {
            list->setCurrentIndex(1 - list->currentIndex());
            return;
        }
        if (checkedGood && checkedBad && restore->isEnabled())
            restore->click();
    });
    probe.start(20);
    QTimer timeout;
    timeout.setSingleShot(true);
    QObject::connect(&timeout, &QTimer::timeout, &studio, [] { qFatal("Recovery dialog timed out"); });
    timeout.start(10000);
    recover->trigger();
    timeout.stop();
    probe.stop();
    waitIdle(studio);
    check(checkedGood && checkedBad && source->toPlainText() == draft && studio.isWindowModified(),
          "Recovered drawing did not preserve unsaved draft and dirty state");
    check(readBytes(original) == initial, "Recovery overwrote the original");
    check(!save(studio, original), "Recovered drawing must not overwrite its origin");
    studio.findChild<QAction *>("restore")->trigger();
    waitIdle(studio);
    check(source->toPlainText() == "A=(1,2)", "Confirmed drawing was not restored");
    auto copy = dir.filePath("recovered.gtype");
    check(save(studio, copy) && !studio.isWindowModified(), "Recovered drawing could not be saved as a new file");
    check(readBytes(original) == initial && !QFile::exists(good) && QFile::exists(bad),
          "Successful save should clear only the adopted recovery copy");
    check(QJsonDocument::fromJson(readBytes(copy)).object()["source"] == "A=(1,2)",
          "Recovered editable document differs from confirmed input");
}
