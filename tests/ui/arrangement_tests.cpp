#include "test_helpers.h"
#include "inspector.h"

#include <QAction>
#include <QCheckBox>
#include <QDialog>
#include <QFile>
#include <QJsonDocument>
#include <QLineEdit>
#include <QListWidget>
#include <QMenu>
#include <QPushButton>
#include <QTemporaryDir>
#include <QTest>
#include <cmath>

void checkArrangement() {
    Studio studio;
    studio.setAttribute(Qt::WA_DontShowOnScreen, QApplication::platformName() != "offscreen");
    studio.resize(1200, 800);
    studio.show();
    studio.activateWindow();
    waitIdle(studio);
    auto *panel = studio.findChild<Inspector *>();
    auto *editor = panel->source;
    const QString source = "A=(0,0)\nB=(2,4)\nC=(10,1)\nD=(-4,5)\nE=(-2,5)\n"
                           "s=segment(D,E)\nM=midpoint(D,E)\nlineAB=line(A,B)\n"
                           "f=formula(A,\"x\")\ng=formula(C,\"y\")\nkey=legend(A,s,\"S\")";
    editor->setPlainText(source);
    ctrlEnter(editor);
    waitIdle(studio);
    check(!panel->hasDraft(), "Arrangement fixture did not apply");

    auto id = [&](const QString &name) {
        return objectItem(panel->objects, name)->data(0, Qt::UserRole).toLongLong();
    };
    auto action = [&](const QString &name) {
        auto *command = studio.findChild<QAction *>(name);
        check(command != nullptr, "Missing arrangement action");
        return command;
    };
    auto select = [&](const QStringList &names) {
        QList<qint64> ids;
        for (const auto &name : names)
            ids.append(id(name));
        panel->selectMany(ids, ids.front());
    };
    auto run = [&](const QString &name) {
        auto *command = action(name);
        check(command->isEnabled(), "Arrangement command unexpectedly disabled");
        command->trigger();
        waitIdle(studio);
    };
    auto undo = [&] {
        run("undo");
        check(editor->toPlainText() == source, "One undo did not restore exact arrangement source");
    };

    // Snap exclusions contain every point that will move and all dependent
    // geometry; swatch references in a legend must not move its series.
    const auto segmentAffected = panel->motionAffected({id("s")});
    check(segmentAffected.contains(id("D")) && segmentAffected.contains(id("E")) &&
              segmentAffected.contains(id("M")) && segmentAffected.contains(id("s")) &&
              segmentAffected.contains(id("key")) && !segmentAffected.contains(id("A")),
          "Motion exclusions missed a moved ancestor/descendant or included independent geometry");
    const auto legendAffected = panel->motionAffected({id("key")});
    check(legendAffected.contains(id("A")) && legendAffected.contains(id("lineAB")) &&
              legendAffected.contains(id("f")) && legendAffected.contains(id("key")) &&
              !legendAffected.contains(id("s")) && !legendAffected.contains(id("D")) &&
              !legendAffected.contains(id("B")),
          "Legend series incorrectly participated in its positional motion closure");

    select({"A", "B"});
    check(panel->arrangeButton->isVisible() && panel->arrangeButton->menu() &&
              panel->arrangeButton->menu()->actions().contains(action("alignLeft")) &&
              action("alignLeft")->isEnabled() && !action("distributeHorizontal")->isEnabled() &&
              !action("distributeHorizontalGaps")->isEnabled(),
          "The contextual arrangement menu is missing or ignored minimum selection size");
    select({"s", "M"});
    check(!action("alignTop")->isEnabled(), "Shared construction roots can be arranged independently");
    select({"A", "lineAB"});
    check(!action("alignLeft")->isEnabled(), "An infinite line exposes finite arrangement");
    select({"A", "f"});
    check(!action("alignVCenter")->isEnabled(), "Mixed annotation/geometry alignment was enabled");
    select({"D"});
    run("lock");
    select({"s", "C"});
    check(!action("alignTop")->isEnabled(), "A locked ancestor does not block arrangement");
    undo();

    const auto stable = QList<qint64>{id("A"), id("B"), id("C")};
    panel->selectMany(stable, stable.front());
    check(action("alignVCenter")->isEnabled() && action("distributeHorizontal")->isEnabled(),
          "Three independent free points cannot be arranged");
    // Use the same QAction exposed by the sidebar menu. It is one engine
    // operation and must retain the same selected identities.
    run("alignVCenter");
    check(panel->selectedIds() == stable && panel->selectedId() == stable.front(),
          "Alignment changed selected identities or the primary");
    Session reference;
    auto aligned = points(request(reference, {{"op", "new"}, {"source", editor->toPlainText()}}));
    check(std::abs(aligned["A"]["y"].toDouble() - 2.) < 1e-9 &&
              std::abs(aligned["B"]["y"].toDouble() - 2.) < 1e-9 &&
              std::abs(aligned["C"]["y"].toDouble() - 2.) < 1e-9 &&
              aligned["D"]["y"].toDouble() == 5.,
          "Vertical center alignment did not preserve independent geometry");
    undo();

    // The command palette must invoke the same distribution command.
    run("palette");
    auto *picker = studio.findChild<QDialog *>("commandPalette");
    check(picker && picker->isVisible(), "Missing command palette for arrangement");
    auto *search = picker->findChild<QLineEdit *>("search");
    search->setText("distributeHorizontal");
    auto *result = picker->findChild<QListWidget *>("results")->currentItem();
    check(result && result->data(Qt::UserRole).toString() == "distributeHorizontal",
          "Horizontal distribution is not discoverable in the palette");
    QTest::keyClick(search, Qt::Key_Return);
    waitIdle(studio);
    auto distributed = points(request(reference, {{"op", "new"}, {"source", editor->toPlainText()}}));
    check(distributed["A"]["x"].toDouble() == 0. &&
              std::abs(distributed["B"]["x"].toDouble() - 5.) < 1e-9 &&
              distributed["C"]["x"].toDouble() == 10.,
          "Horizontal distribution did not evenly space the selected centers");
    check(panel->selectedIds() == stable, "Distribution lost the selection");
    undo();

    // Unlike equal center spacing, equal edge gaps account for the width of
    // the outer segment. The point A should move right of 3.5 (the center
    // spacing result), while both outer objects remain fixed.
    select({"s", "A", "C"});
    run("distributeHorizontalGaps");
    auto gaps = points(request(reference, {{"op", "new"}, {"source", editor->toPlainText()}}));
    const auto innerX = gaps["A"]["x"].toDouble();
    check(innerX > 3.5 && innerX < 4.5 && gaps["D"]["x"].toDouble() == -4. &&
              gaps["E"]["x"].toDouble() == -2. && gaps["C"]["x"].toDouble() == 10.,
          "Equal gap distribution behaved like equal center spacing or moved the outer objects");
    undo();

    // Standalone formulas align their visible labels, never their anchors.
    // Native saves let this test verify manual offset changes and their undo
    // independently from the unchanged source text.
    QTemporaryDir folder;
    check(folder.isValid(), "Cannot create arrangement test directory");
    auto save = [&](const QString &name) {
        const auto file = folder.filePath(name);
        studio.saveFile(file, [](bool ok) { check(ok, "Cannot save arrangement fixture"); });
        waitIdle(studio);
        QFile input(file);
        check(input.open(QIODevice::ReadOnly), "Cannot inspect saved arrangement fixture");
        return QJsonDocument::fromJson(input.readAll()).object();
    };
    const auto original = save("before.gtype");
    select({"f", "g"});
    run("alignLeft");
    const auto changed = save("after.gtype");
    const auto items = changed["objects"].toObject();
    check(editor->toPlainText() == source && changed["source"] == original["source"] &&
              items["f"].toObject()["offset"].isArray() && items["g"].toObject()["offset"].isArray(),
          "Standalone label alignment changed a construction or failed to set offsets");
    undo();
    check(save("undo.gtype") == original, "One undo did not restore the label alignment document");
}
