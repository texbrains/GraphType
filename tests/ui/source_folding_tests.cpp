#include "test_helpers.h"
#include "editor/source_editor.h"

#include <QClipboard>
#include <QSignalBlocker>
#include <QScrollBar>
#include <QSettings>
#include <QSignalSpy>
#include <QTextBlock>
#include <QTextLayout>
#include <QTest>

void checkSourceFolding() {
    SourceEditor source;
    source.resize(640, 480);
    source.show();
    const QString original =
        "# First construction\n"
        "# Two comment lines\n"
        "A = (0, 0)\n"
        "B = (1, 0)\n"
        "\n"
        "C = midpoint(A, B)\n"
        "D = midpoint(A, C)\n"
        "# Second construction\n"
        "E = midpoint(B, C)\n"
        "F = midpoint(E, B)\n";
    source.setPlainText(original);
    QApplication::processEvents();

    auto block = [&](int line) { return source.document()->findBlockByNumber(line - 1); };
    auto visible = [&](int line) { return block(line).isVisible(); };
    auto *gutter = source.findChild<QWidget *>("sourceGutter");
    check(gutter, "Source folding gutter is missing");
    const int lineCount = source.blockCount();
    auto clickFold = [&](int line) {
        const auto point = source.cursorRect(QTextCursor(block(line))).center();
        const auto y = gutter->mapFromGlobal(source.viewport()->mapToGlobal(point)).y();
        QTest::mouseClick(gutter, Qt::LeftButton, Qt::NoModifier, {gutter->width() - 8, y});
        QApplication::processEvents();
    };

    clickFold(1);
    check(visible(1) && !visible(2) && !visible(3) && !visible(4) && visible(5) && visible(6),
          "Gutter did not fold the comment-headed group only");
    check(source.toPlainText() == original && source.blockCount() == lineCount
              && !source.document()->isUndoAvailable(),
          "Folding must not change source text, line count, or text undo history");
    // Use the shifted visible row, not its original pixel offset.
    clickFold(6);
    check(visible(6) && !visible(7) && visible(8), "Gutter missed a declaration block after an earlier fold");
    source.locateDeclaration(4);
    check(source.textCursor().blockNumber() == 3 && visible(2) && visible(3) && visible(4)
              && !visible(7) && source.toPlainText() == original,
          "Locate must reveal only the enclosing source section");

    source.foldAll();
    check(visible(1) && !visible(4) && visible(6) && !visible(7) && visible(8) && !visible(10)
              && source.textCursor().blockNumber() == 0,
          "Fold all must retain group headers and move a hidden caret to its header");

    // A real engine-side text patch uses document updates even while the editor's
    // signals are blocked. Insert a blank line before all headers; folds must
    // track their blocks instead of stale absolute line numbers.
    {
        const QSignalBlocker blocker(&source);
        QTextCursor patch(block(1));
        patch.insertText("\n");
    }
    QApplication::processEvents();
    check(source.toPlainText() == "\n" + original && source.blockCount() == lineCount + 1
              && visible(2) && !visible(5) && visible(7) && !visible(8)
              && visible(9) && !visible(11),
          "Engine text patches must keep source folds associated with their headings");
    source.unfoldAll();
    for (int line = 1; line <= source.blockCount(); ++line)
        check(visible(line), "Unfold all left a source line hidden");
    check(source.document()->isUndoAvailable(), "Folding must preserve text undo history");
    source.undo();
    check(source.toPlainText() == original && source.blockCount() == lineCount,
          "Text undo after a blocked engine patch must retain the whole source");

    source.foldAll();
    auto caret = QTextCursor(block(1));
    caret.movePosition(QTextCursor::EndOfBlock);
    source.setTextCursor(caret);
    QTest::keyClick(&source, Qt::Key_Delete);
    check(source.toPlainText() == original && visible(2) && visible(4) && !visible(7),
          "Delete at a folded boundary must reveal the section without silently merging hidden lines");
    source.setPlainText("Z = (0, 0)\n");
    check(source.toPlainText() == "Z = (0, 0)\n" && visible(1) && visible(2),
          "Opening a replacement source must not leave old hidden text state");
    // A realistic dense construction should become compact, not retain empty
    // rows or a scrollbar spanning invisible declarations.
    QString dense = "# Dense scene\n";
    for (int i = 0; i < 511; ++i)
        dense += QString("P%1 = (%1, 0)\n").arg(i);
    source.setPlainText(dense);
    QApplication::processEvents();
    const int fullScroll = source.verticalScrollBar()->maximum();
    source.foldAll();
    QApplication::processEvents();
    check(fullScroll > 100 && source.verticalScrollBar()->maximum() < fullScroll / 10
              && source.toPlainText() == dense && !visible(512),
          "Dense source folding must remove hidden rows from the viewport and scrollbar");
    // A canvas-driven rename/move patch may modify an invisible declaration.
    // Its group should remain folded and its full text must persist.
    {
        const QSignalBlocker blocker(&source);
        QTextCursor patch(block(256));
        patch.insertText("renamed");
    }
    QApplication::processEvents();
    check(!visible(256) && block(256).text().startsWith("renamed"),
          "An engine patch inside a folded range must remain in the actual document");
    source.locateDeclaration(256);
    check(visible(256) && source.textCursor().blockNumber() == 255
              && source.viewport()->rect().contains(source.cursorRect().center()),
          "Locate must reveal a folded declaration in a dense construction");
    // The raw source API preserves NBSP and supplementary scalars even though
    // QPlainTextEdit::toPlainText would normalize NBSP.
    const QString crlf = QString::fromUtf8("# A\xc2\xa0" "B \xf0\x9f\x98\x80\r\nA=(0,0)\r\n");
    source.syncFromEngine(crlf, true);
    const auto logical = SourceEditor::editorText(crlf);
    check(source.sourceText() == logical && source.toPlainText() != logical,
          "Source extraction lost NBSP or logical CRLF");
    auto changedText = crlf;
    changedText.replace("0,0", "12,4").replace(QString::fromUtf8("\xf0\x9f\x98\x80"),
                                                    QString::fromUtf8("\xf0\x9f\x98\x81"));
    source.syncFromEngine(changedText, false);
    check(source.sourceText() == SourceEditor::editorText(changedText),
          "Editor patch split a UTF-16 surrogate or used raw CRLF positions");
    source.selectAll();
    source.copy();
    check(QApplication::clipboard()->text() == source.sourceText(), "Copy changed literal source characters");
    auto end = source.textCursor();
    end.movePosition(QTextCursor::End);
    source.setTextCursor(end);
    const auto beforePaste = source.sourceText();
    int rejected = 0;
    QObject::connect(&source, &SourceEditor::unsafeInput, [&] { ++rejected; });
    for (auto bad : {0x1, 0x2028, 0x2029, 0xfdd0, 0xfdd1, 0xd800, 0xd}) {
        const QString clipboard = "x" + QString(QChar(bad)) + "y";
        QApplication::clipboard()->setText(clipboard);
        source.paste();
        check(source.sourceText() == beforePaste, "An unsafe paste changed source");
    }
    check(rejected == 7, "Unsafe paste did not report every rejected character");
    QApplication::clipboard()->setText(QString::fromUtf8("# x\xc2\xa0" "y\r\n# next"));
    source.paste();
    check(source.sourceText() == beforePaste + QString::fromUtf8("# x\xc2\xa0" "y\n# next"),
          "Normal CRLF clipboard text or NBSP was not preserved logically");
    // Narrow source pane: a long logical declaration may span many visual
    // rows, but its fold control, line number, and source identity are singular.
    const QString statement = "a=scalar(" + QString("sin(1)+").repeated(20) + "1)";
    const QString wrapped = statement + "\nB=(0,0)\nC=(1,0)\n\nD=(2,0)";
    source.resize(265, 300);
    source.setPlainText(wrapped);
    source.setVisualWrap(true);
    QApplication::processEvents();
    check(source.visualWrap() && source.horizontalScrollBar()->maximum() == 0
              && !source.horizontalScrollBar()->isVisible()
              && block(1).layout()->lineCount() > 2 && source.blockCount() == 5,
          "Visual wrap did not fit a long logical line to a narrow source viewport");
    auto continuation = QTextCursor(block(1));
    continuation.setPosition(block(1).position() + block(1).layout()->lineAt(1).textStart() + 1);
    source.setTextCursor(continuation);
    source.ensureCursorVisible();
    QSignalSpy activated(&source, &SourceEditor::lineActivated);
    QTest::mouseClick(source.viewport(), Qt::LeftButton, Qt::NoModifier, source.cursorRect().center());
    check(!activated.isEmpty() && activated.last().first().toInt() == 1,
          "A continuation row reported a different logical source line");
    const auto continuationY = gutter->mapFromGlobal(source.viewport()->mapToGlobal(source.cursorRect(continuation).center())).y();
    QTest::mouseClick(gutter, Qt::LeftButton, Qt::NoModifier, {gutter->width() - 8, continuationY});
    check(visible(2) && visible(3), "A wrapped continuation duplicated the gutter fold target");
    source.locateDeclaration(1);
    check(source.extraSelections().first().cursor.selectedText() == statement,
          "A wrapped declaration highlight omitted its continuation rows");
    clickFold(1);
    check(visible(1) && !visible(2) && !visible(3) && block(2).lineCount() == 0,
          "Fold control was not anchored to the first visual row");
    const auto foldedPosition = source.textCursor().position();
    source.setVisualWrap(false);
    QApplication::processEvents();
    check(!source.visualWrap() && source.horizontalScrollBar()->maximum() > 0
              && source.horizontalScrollBar()->isVisible() && !visible(2) && block(2).lineCount() == 0
              && source.textCursor().position() == foldedPosition && source.sourceText() == wrapped,
          "Turning wrap off changed a folded document or failed to restore horizontal scrolling");
    {
        SourceEditor another;
        check(!another.visualWrap(), "Wrap preference was not persisted for another editor");
    }
    source.setVisualWrap(true);
    source.resize(215, 250);
    QApplication::processEvents();
    check(!visible(2) && !visible(3) && block(2).lineCount() == 0
              && source.horizontalScrollBar()->maximum() == 0 && source.sourceText() == wrapped,
          "Wrapping or resizing restored hidden fold rows");
    source.locateDeclaration(3);
    QApplication::processEvents();
    check(visible(2) && visible(3) && source.textCursor().blockNumber() == 2
              && source.viewport()->rect().contains(source.cursorRect().center())
              && block(1).layout()->lineCount() > 2,
          "Locate after a wrap change failed to reveal and scroll to the logical declaration");
    source.locateDeclaration(1);
    auto selection = QTextCursor(block(1));
    selection.setPosition(block(1).position() + 10);
    selection.setPosition(block(1).position() + 80, QTextCursor::KeepAnchor);
    source.setTextCursor(selection);
    source.setVisualWrap(false);
    source.setVisualWrap(true);
    check(source.textCursor().position() == selection.position() && source.textCursor().anchor() == selection.anchor()
              && source.textCursor().selectedText() == selection.selectedText() && source.sourceText() == wrapped
              && !source.document()->isUndoAvailable(),
          "Visual wrap changed a source selection or created a text undo command");
    source.moveCursor(QTextCursor::End);
    source.insertPlainText("\n# draft");
    const auto draft = source.sourceText();
    source.setVisualWrap(false);
    source.setVisualWrap(true);
    check(source.sourceText() == draft && source.document()->isUndoAvailable(),
          "Visual wrap changed the unfinished draft or cleared its text history");
    source.undo();
    check(source.sourceText() == wrapped, "Text undo after wrap change did not restore the exact draft");
    source.close();
}
