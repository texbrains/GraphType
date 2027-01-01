#include "test_helpers.h"
#include "editor/source_editor.h"

#include <QCheckBox>
#include <QFile>
#include <QJsonDocument>
#include <QTemporaryDir>

void checkSourcePolicy() {
    QTemporaryDir temp;
    check(temp.isValid(), "Source policy fixture directory is unavailable");
    Session reference;
    const auto raw = QString::fromUtf8("# x\xc2\xa0" "y \xf0\x9f\x98\x80\r\nA=(0,0) # ")
        + QString("longsource").repeated(30) + "\r\nB=(4,0)\r\ns=segment(A,B)\r\n";
    const auto frame = request(reference, {{"op", "new"}, {"source", raw}});
    check(frame["ok"].toBool(), "Engine refused valid CRLF/NBSP fixture");
    auto write = [&](QString file, QJsonObject document) {
        QFile output(file);
        check(output.open(QIODevice::WriteOnly), "Could not create source policy fixture");
        check(output.write(QJsonDocument(document).toJson(QJsonDocument::Compact)) > 0,
              "Could not write source policy fixture");
    };
    auto read = [&](QString file) {
        QFile input(file);
        check(input.open(QIODevice::ReadOnly), "Could not reopen saved source policy fixture");
        return QJsonDocument::fromJson(input.readAll()).object();
    };
    const auto originalFile = temp.filePath("logical-lines.gtype");
    write(originalFile, frame["document"].toObject());

    Studio studio;
    studio.show();
    waitIdle(studio);
    auto *source = studio.findChild<SourceEditor *>();
    auto *canvas = studio.findChild<Canvas *>();
    check(source && canvas, "Studio lacks source or canvas");
    auto open = [&](const QString &file) {
        std::optional<bool> done;
        studio.openFile(file, [&](bool ok) { done = ok; });
        waitFor([&] { return done.has_value(); }, "Open did not complete");
        waitIdle(studio);
        return *done;
    };
    auto save = [&](const QString &file) {
        std::optional<bool> done;
        studio.saveFile(file, [&](bool ok) { done = ok; });
        waitFor([&] { return done.has_value(); }, "Save did not complete");
        waitIdle(studio);
        return *done;
    };
    check(open(originalFile), "Could not open CRLF/NBSP drawing");
    check(source->sourceText() == SourceEditor::editorText(raw) && canvas->isEnabled()
              && !studio.isWindowModified(), "Opening CRLF/NBSP created a phantom draft");
    auto *wrap = studio.findChild<QCheckBox *>("wrapSource");
    check(wrap && wrap->isChecked() && source->visualWrap(), "Source toolbar lacks the default visual-wrap preference");
    wrap->click();
    check(!wrap->isChecked() && !source->visualWrap() && !studio.isWindowModified(),
          "Visual wrap toggle created a new native document or draft revision");
    wrap->click();
    check(wrap->isChecked() && source->visualWrap() && source->sourceText() == SourceEditor::editorText(raw)
              && !studio.isWindowModified() && canvas->isEnabled(),
          "Source wrap changed native CRLF or NBSP, or disabled the canvas");
    const auto wrapFile = temp.filePath("visual-wrap.gtype");
    check(save(wrapFile) && read(wrapFile)["source"].toString() == raw,
          "Saving after visual wrap changed native source bytes");
    check(open(wrapFile) && source->sourceText() == SourceEditor::editorText(raw) && !studio.isWindowModified(),
          "Reopening a wrapped native drawing changed its logical source");

    const auto start = location(*canvas, points(frame)["A"]);
    mouse(canvas, QEvent::MouseButtonPress, start);
    mouse(canvas, QEvent::MouseMove, start + QPoint(25, 12));
    mouse(canvas, QEvent::MouseButtonRelease, start + QPoint(25, 12));
    waitIdle(studio);
    check(canvas->isEnabled() && studio.isWindowModified(), "Canvas edit stranded the CRLF source in draft state");
    const auto movedFile = temp.filePath("moved.gtype");
    check(save(movedFile), "Cannot save moved CRLF drawing");
    const auto moved = read(movedFile)["source"].toString();
    check(moved != raw && moved.contains("\r\n") && moved.contains(QChar(0xa0))
              && source->sourceText() == SourceEditor::editorText(moved),
          "Canvas source patch changed unaffected CRLF/NBSP or used incorrect offsets");

    source->appendPlainText(QString::fromUtf8("# edit\xc2\xa0" "comment"));
    ctrlEnter(source);
    waitIdle(studio);
    check(canvas->isEnabled(), "Source apply lost NBSP or left a phantom draft");
    const auto editedFile = temp.filePath("edited.gtype");
    check(save(editedFile), "Could not save edited logical source");
    const auto edited = read(editedFile);
    check(edited["source"].toString() == source->sourceText() && edited["source"].toString().contains(QChar(0xa0))
              && !edited["source"].toString().contains('\r'),
          "Edited source was not saved as LF with exact NBSP");

    auto invalid = edited;
    invalid["source"] = "# unsafe" + QString(QChar(0x2029)) + "\n" + edited["source"].toString();
    const auto badFile = temp.filePath("invalid.gtype");
    write(badFile, invalid);
    check(!open(badFile), "Engine accepted an unsafe paragraph delimiter");
    check(source->sourceText() == edited["source"].toString() && canvas->isEnabled(),
          "Rejected native file replaced the current source");
    studio.close();
}
