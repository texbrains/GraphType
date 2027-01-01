#include "test_helpers.h"
#include "editor/source_editor.h"

#include <QSignalBlocker>
#include <QScrollBar>
#include <QTextBlock>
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
    source.close();
}
