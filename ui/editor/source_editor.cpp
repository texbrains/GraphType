#include "source_editor.h"
#include "theme.h"
#include "source_policy.h"

#include <QAbstractTextDocumentLayout>
#include <QEvent>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QHelpEvent>
#include <QInputMethodEvent>
#include <QKeyEvent>
#include <QMenu>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QRegularExpression>
#include <QScopedValueRollback>
#include <QScrollBar>
#include <QSettings>
#include <QSyntaxHighlighter>
#include <QTextBlock>
#include <QTextLayout>
#include <QToolTip>
#include <utility>

namespace {
constexpr int foldWidth = 16;
constexpr auto wrapSetting = "workspace/sourceWrap";


class DrawingHighlighter final : public QSyntaxHighlighter {
public:
    using QSyntaxHighlighter::QSyntaxHighlighter;

private:
    void highlightBlock(const QString &line) override {
        static const QRegularExpression tokens(
            R"rx("(?:\\.|[^"\\])*"|#.*|[a-zA-Z_]\w*(?=\s*\()|(?<!\w)[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?)rx");
        auto matches = tokens.globalMatch(line);
        while (matches.hasNext()) {
            const auto match = matches.next();
            const auto first = match.capturedView().front();
            const auto &c = Theme::colors();
            const auto color = first == '"' ? c.codeString : first == '#' ? c.codeComment : first.isLetter() || first == '_'
                ? c.codeFunction : c.codeNumber;
            setFormat(match.capturedStart(), match.capturedLength(), color);
        }
    }
};
}

class SourceEditor::Gutter final : public QWidget {
public:
    explicit Gutter(SourceEditor *editor) : QWidget(editor), source(editor) {
        setObjectName("sourceGutter");
        setAccessibleName(SourceEditor::tr("Source line numbers and folding"));
    }

private:
    QRect rowFor(const QTextBlock &block) const {
        const auto geometry = source->blockBoundingGeometry(block).translated(source->contentOffset());
        return QRect(0, qRound(geometry.top()), width(), qRound(geometry.height()));
    }

    QRect firstRowFor(const QTextBlock &block, const QRect &row) const {
        // A wrapped block owns one source line number and one fold control.
        // Anchor both to the first visual row, not the middle of the block.
        const auto *layout = block.layout();
        if (layout && layout->lineCount()) {
            const auto line = layout->lineAt(0);
            return QRect(row.left(), row.top() + qRound(line.y()), row.width(), qMax(1, qRound(line.height())));
        }
        return QRect(row.left(), row.top(), row.width(), qMax(1, source->fontMetrics().lineSpacing()));
    }

    int foldAt(QPoint position) const {
        if (position.x() < width() - foldWidth)
            return -1;
        for (auto block = source->firstVisibleBlock(); block.isValid(); block = block.next()) {
            if (!block.isVisible())
                continue;
            const auto row = rowFor(block);
            if (row.top() >= height())
                break;
            const int start = block.blockNumber();
            if (firstRowFor(block, row).contains(position) && source->folds.contains(start))
                return start;
        }
        return -1;
    }

    void paintEvent(QPaintEvent *) override {
        QPainter painter(this);
        painter.setFont(source->font());
        painter.fillRect(rect(), source->palette().base());
        const int selectedFold = source->enclosingFold(source->declarationLine - 1);
        const int diagnosticFold = source->enclosingFold(source->diagnosticLine - 1);
        for (auto block = source->firstVisibleBlock(); block.isValid(); block = block.next()) {
            if (!block.isVisible())
                continue;
            const auto row = rowFor(block);
            if (row.top() >= height())
                break;
            const int start = block.blockNumber();
            const int number = start + 1;
            const bool selected = number == source->declarationLine || selectedFold == start;
            if (selected) {
                painter.fillRect(row, Theme::colors().selection);
                painter.fillRect(0, row.top(), 2, row.height(), Theme::colors().accent);
            }
            const auto first = firstRowFor(block, row);
            const bool diagnostic = number == source->diagnosticLine ||
                diagnosticFold == start;
            if (source->diagnosticLine && diagnostic)
                painter.fillRect(QRect(0, first.top(), 3, first.height()), Theme::colors().errorText);
            painter.setPen((source->diagnosticLine && diagnostic ? Theme::colors().errorText : (selected ? Theme::colors().accentText : Theme::colors().subtle)));
            painter.drawText(first.adjusted(0, 0, -foldWidth - 5, 0), Qt::AlignRight | Qt::AlignVCenter,
                             QString::number(number));
            if (source->folds.contains(start)) {
                const QPointF center(width() - foldWidth / 2., first.center().y());
                const QPolygonF triangle = source->folded(start)
                    ? QPolygonF{center + QPointF(-2.5, -4), center + QPointF(3, 0), center + QPointF(-2.5, 4)}
                    : QPolygonF{center + QPointF(-4, -2.5), center + QPointF(4, -2.5), center + QPointF(0, 3)};
                painter.save();
                painter.setRenderHint(QPainter::Antialiasing);
                painter.setBrush(painter.pen().color());
                painter.setPen(Qt::NoPen);
                painter.drawPolygon(triangle);
                painter.restore();
            }
        }
    }

    void mousePressEvent(QMouseEvent *event) override {
        if (event->button() == Qt::LeftButton) {
            const int start = foldAt(event->position().toPoint());
            if (start >= 0) {
                foldPress = true;
                source->toggleFold(start);
                QToolTip::hideText();
                event->accept();
                return;
            }
        }
        QWidget::mousePressEvent(event);
    }

    void mouseReleaseEvent(QMouseEvent *event) override {
        if (event->button() == Qt::LeftButton && std::exchange(foldPress, false)) {
            event->accept();
            return;
        }
        QWidget::mouseReleaseEvent(event);
    }

    void contextMenuEvent(QContextMenuEvent *event) override {
        QMenu menu(this);
        menu.addAction(SourceEditor::tr("Fold all"), source, &SourceEditor::foldAll);
        menu.addAction(SourceEditor::tr("Unfold all"), source, &SourceEditor::unfoldAll);
        menu.exec(event->globalPos());
    }

    bool event(QEvent *event) override {
        if (event->type() == QEvent::ToolTip) {
            const auto *help = static_cast<QHelpEvent *>(event);
            const int start = foldAt(help->pos());
            if (start >= 0) {
                const auto tip = source->folded(start)
                    ? SourceEditor::tr("Expand lines %1–%2")
                    : SourceEditor::tr("Collapse lines %1–%2");
                QToolTip::showText(help->globalPos(), tip.arg(start + 2).arg(source->folds.value(start) + 1), this);
                return true;
            }
            QToolTip::hideText();
            event->ignore();
            return true;
        }
        return QWidget::event(event);
    }

    SourceEditor *source;
    bool foldPress = false;
};

SourceEditor::SourceEditor(QWidget *parent) : QPlainTextEdit(parent), gutter(new Gutter(this)) {
    auto mono = QFontDatabase::systemFont(QFontDatabase::FixedFont);
    mono.setFamilies({"Cascadia Mono", "Menlo", "DejaVu Sans Mono", "Consolas", mono.family()});
    setFont(mono);
    applyVisualWrap(QSettings().value(wrapSetting, true).toBool());
    auto *highlighter = new DrawingHighlighter(document());
    connect(&Theme::controller(), &Theme::Controller::changed, this, [this, highlighter] {
        const QScopedValueRollback guard(updatingFolds, true);
        highlighter->rehighlight();
        setDeclarationLine(declarationLine);
        viewport()->update();
        gutter->update();
    });

    // Studio blocks editor signals when applying a patch from the engine. Observe
    // the document itself, so structural changes cannot strand hidden text.
    connect(document(), &QTextDocument::blockCountChanged, this, &SourceEditor::layoutGutter);
    connect(document(), &QTextDocument::contentsChanged, this, &SourceEditor::refreshFolds);
    connect(this, &QPlainTextEdit::updateRequest, gutter, qOverload<>(&QWidget::update));
    connect(this, &QPlainTextEdit::cursorPositionChanged, this, [this] {
        if (updatingFolds)
            return;
        reveal(textCursor().blockNumber());
        // Wait for a click to finish before the properties panel can move the editor.
        if (hasFocus() && !(QGuiApplication::mouseButtons() & Qt::LeftButton))
            emit lineActivated(textCursor().blockNumber() + 1);
    });
    layoutGutter();
}

bool SourceEditor::visualWrap() const {
    return lineWrapMode() == WidgetWidth;
}

void SourceEditor::applyVisualWrap(bool enabled) {
    const QScopedValueRollback guard(updatingFolds, true);
    setWordWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
    setLineWrapMode(enabled ? WidgetWidth : NoWrap);
    setHorizontalScrollBarPolicy(enabled ? Qt::ScrollBarAlwaysOff : Qt::ScrollBarAsNeeded);
    if (enabled)
        horizontalScrollBar()->setValue(0);
    applyFolds();
    setDeclarationLine(declarationLine);
    layoutGutter();
}

void SourceEditor::setVisualWrap(bool enabled) {
    if (visualWrap() == enabled)
        return;
    applyVisualWrap(enabled);
    QSettings().setValue(wrapSetting, enabled);
}

bool SourceEditor::folded(int start) const {
    return collapsed.contains(start);
}

void SourceEditor::setFolded(int start, bool collapse) {
    if (!collapse) {
        collapsed.remove(start);
    } else if (!folded(start)) {
        const auto block = document()->findBlockByNumber(start);
        if (!block.isValid())
            return;
        // A tracked cursor inside the heading moves with insertions/deletions.
        // Do not anchor at the very start: a newline inserted before that
        // heading must carry its fold to the following block.
        QTextCursor anchor(block);
        anchor.movePosition(QTextCursor::NextCharacter);
        collapsed.insert(start, {anchor, block.text()});
    }
}

int SourceEditor::enclosingFold(int blockNumber) const {
    auto it = folds.upperBound(blockNumber);
    if (it == folds.cbegin())
        return -1;
    --it;
    return blockNumber > it.key() && blockNumber <= it.value() && folded(it.key()) ? it.key() : -1;
}

void SourceEditor::applyFolds(bool moveCursor) {
    const QScopedValueRollback guard(updatingFolds, true);
    // Collapsing is a presentation operation, not an edit. Move any caret in
    // the hidden range to the header; navigation/locate can reveal it later.
    if (moveCursor) {
        const auto cursor = textCursor();
        const int start = enclosingFold(cursor.blockNumber());
        const int anchor = enclosingFold(document()->findBlock(cursor.anchor()).blockNumber());
        if (start >= 0 || anchor >= 0)
            setTextCursor(QTextCursor(document()->findBlockByNumber(start >= 0 ? start : anchor)));
    }

    int hiddenThrough = -1;
    bool changed = false;
    for (auto block = document()->begin(); block.isValid(); block = block.next()) {
        const int number = block.blockNumber();
        const bool visible = number > hiddenThrough;
        if (block.isVisible() != visible) {
            block.setVisible(visible);
            // Seed the restored visual count; marking the contents dirty
            // lets Qt recalculate it for the current viewport and wrap mode.
            const auto *textLayout = block.layout();
            block.setLineCount(visible && textLayout ? qMax(1, textLayout->lineCount()) : (visible ? 1 : 0));
            changed = true;
        } else if (!visible && block.lineCount()) {
            // A wrap/width relayout must not restore scrollable hidden rows.
            block.setLineCount(0);
            changed = true;
        }
        if (visible && folds.contains(number) && folded(number))
            hiddenThrough = folds.value(number);
    }
    if (changed) {
        document()->markContentsDirty(0, document()->characterCount());
        // Visibility changed the document's visual line count without changing
        // its text. Explicitly notify the plain text view to recalculate scroll
        // ranges; the standard layout notification can omit this case.
        auto *layout = document()->documentLayout();
        emit layout->documentSizeChanged(layout->documentSize());
    }
    viewport()->update();
    gutter->update();
}

void SourceEditor::refreshFolds() {
    if (updatingFolds)
        return;
    // The drawing language has one declaration per line. A blank line or a
    // comment following declarations starts a new group. Leading comment lines
    // stay with the following declarations, giving hand-written chapters a title.
    folds.clear();
    auto block = document()->begin();
    while (block.isValid()) {
        const auto text = block.text().trimmed();
        if (text.isEmpty()) {
            block = block.next();
            continue;
        }
        const int start = block.blockNumber();
        bool declarations = !text.startsWith('#');
        block = block.next();
        int end = start;
        while (block.isValid()) {
            const auto next = block.text().trimmed();
            if (next.isEmpty() || (declarations && next.startsWith('#')))
                break;
            declarations |= !next.startsWith('#');
            end = block.blockNumber();
            block = block.next();
        }
        if (end > start)
            folds.insert(start, end);
    }
    // Reassociate old folds with their tracked header cursors. If the heading
    // itself changed or disappeared, leave the new section expanded rather
    // than accidentally hiding an unrelated region after a replacement.
    QMap<int, FoldAnchor> tracked;
    for (const auto &anchor : std::as_const(collapsed)) {
        const auto heading = anchor.cursor.block();
        if (heading.isValid() && folds.contains(heading.blockNumber()) && heading.text() == anchor.heading)
            tracked.insert(heading.blockNumber(), anchor);
    }
    collapsed.swap(tracked);

    // A text edit/undo may land inside a formerly collapsed range. Never leave
    // an invisible insertion cursor after the document has changed.
    const int active = enclosingFold(textCursor().blockNumber());
    if (active >= 0)
        setFolded(active, false);
    applyFolds();
}

void SourceEditor::reveal(int blockNumber) {
    const int start = enclosingFold(blockNumber);
    if (start >= 0) {
        setFolded(start, false);
        applyFolds();
    }
}

void SourceEditor::toggleFold(int start) {
    if (folds.contains(start)) {
        setFolded(start, !folded(start));
        applyFolds(true);
    }
}

void SourceEditor::foldAll() {
    for (auto it = folds.cbegin(); it != folds.cend(); ++it)
        setFolded(it.key(), true);
    applyFolds(true);
}

void SourceEditor::unfoldAll() {
    for (auto it = folds.cbegin(); it != folds.cend(); ++it)
        setFolded(it.key(), false);
    applyFolds();
}

QString SourceEditor::editorText(QString text) {
    return SourcePolicy::editorText(std::move(text));
}

QString SourceEditor::sourceText() const {
    // Unlike toPlainText(), raw text preserves a literal non-breaking space.
    // Each paragraph separator generated by the editor denotes a source LF.
    return document()->toRawText().replace(QChar(0x2029), '\n');
}

bool SourceEditor::losslessInput(QStringView text) {
    return SourcePolicy::losslessInput(text);
}

QString SourceEditor::unsafeInputMessage() {
    return tr("Source contains a control, special line or frame character. Use ordinary line breaks or JSON escapes in quoted text.");
}

void SourceEditor::syncFromEngine(const QString &text, bool reset) {
    const auto next = editorText(text);
    const auto before = sourceText();
    if (before == next)
        return;
    if (reset) {
        setPlainText(next);
        return;
    }
    // Engine deltas index exact UTF-16 code units, including CRLF.
    // Our editor only has LF blocks. Derive a single patch in editor
    // coordinates, retaining fold anchors and cursor tracking. Split only
    // on scalar boundaries so supplementary characters remain intact.
    qsizetype prefix = 0;
    while (prefix < before.size() && prefix < next.size() && before[prefix] == next[prefix])
        ++prefix;
    if (prefix > 0 && before[prefix - 1].isHighSurrogate())
        --prefix;
    qsizetype suffix = 0;
    while (suffix < before.size() - prefix && suffix < next.size() - prefix
           && before[before.size() - 1 - suffix] == next[next.size() - 1 - suffix])
        ++suffix;
    if (suffix > 0 && before[before.size() - suffix].isLowSurrogate())
        --suffix;
    auto cursor = textCursor();
    cursor.setPosition(int(prefix));
    cursor.setPosition(int(before.size() - suffix), QTextCursor::KeepAnchor);
    cursor.insertText(next.mid(prefix, next.size() - prefix - suffix));
}

void SourceEditor::keyPressEvent(QKeyEvent *event) {
    // Standard editor commands can report a C0 key text (e.g. Ctrl+C,
    // Backspace, Return). Qt handles those as commands, not source text.
    const auto keyText = event->text();
    const bool command = keyText.size() == 1 && keyText[0].unicode() < 0x20
        && (event->key() >= Qt::Key_Escape
            || (event->modifiers() & (Qt::ControlModifier | Qt::MetaModifier)));
    if (!command && !losslessInput(keyText)) {
        emit unsafeInput();
        event->accept();
        return;
    }
    const auto cursor = textCursor();
    const auto block = cursor.block();
    if (!cursor.hasSelection()) {
        // Avoid an invisible newline merge, just as a code editor reveals the
        // hidden section before a Delete or Backspace at its boundary.
        if (event->key() == Qt::Key_Delete && cursor.atBlockEnd() && folded(block.blockNumber())) {
            toggleFold(block.blockNumber());
            event->accept();
            return;
        }
        if (event->key() == Qt::Key_Backspace && cursor.atBlockStart() && block.previous().isValid()
            && !block.previous().isVisible()) {
            reveal(block.previous().blockNumber());
            event->accept();
            return;
        }
        if (folded(block.blockNumber()) && ((!event->text().isEmpty() && event->text().front().isPrint()) || event->key() == Qt::Key_Return
                                           || event->key() == Qt::Key_Enter || event->key() == Qt::Key_Backspace))
            toggleFold(block.blockNumber());
    }
    QPlainTextEdit::keyPressEvent(event);
}

void SourceEditor::inputMethodEvent(QInputMethodEvent *event) {
    if (!losslessInput(event->commitString()) || !losslessInput(event->preeditString())) {
        emit unsafeInput();
        event->ignore();
        return;
    }
    QPlainTextEdit::inputMethodEvent(event);
}

void SourceEditor::insertFromMimeData(const QMimeData *mime) {
    if (!mime->hasText() || isReadOnly())
        return;
    const auto text = mime->text();
    if (!losslessInput(text)) {
        emit unsafeInput();
        return;
    }
    const int start = textCursor().blockNumber();
    if (folded(start))
        toggleFold(start);
    insertPlainText(editorText(text));
}

QMimeData *SourceEditor::createMimeDataFromSelection() const {
    auto *mime = new QMimeData;
    mime->setText(textCursor().selectedText().replace(QChar(0x2029), '\n'));
    return mime;
}

void SourceEditor::mouseReleaseEvent(QMouseEvent *event) {
    QPlainTextEdit::mouseReleaseEvent(event);
    if (event->button() == Qt::LeftButton && !textCursor().hasSelection())
        emit lineActivated(textCursor().blockNumber() + 1);
}

void SourceEditor::layoutGutter() {
    const int width = fontMetrics().horizontalAdvance(QString::number(qMax(99, blockCount()))) + 18 + foldWidth;
    if (viewportMargins().left() != width)
        setViewportMargins(width, 0, 0, 0);
    const auto view = viewport()->geometry();
    gutter->setGeometry(view.left() - width, view.top(), width, view.height());
    gutter->update();
}

void SourceEditor::resizeEvent(QResizeEvent *event) {
    QPlainTextEdit::resizeEvent(event);
    if (!updatingFolds && !collapsed.isEmpty())
        applyFolds();
    layoutGutter();
}

void SourceEditor::changeEvent(QEvent *event) {
    QPlainTextEdit::changeEvent(event);
    if (event->type() == QEvent::LanguageChange)
        gutter->setAccessibleName(tr("Source line numbers and folding"));
    if (event->type() == QEvent::FontChange)
        layoutGutter();
}

void SourceEditor::setDiagnosticLine(int line) {
    diagnosticLine = line > 0 && line <= blockCount() ? line : 0;
    gutter->update();
}

void SourceEditor::setDeclarationLine(int line) {
    declarationLine = line > 0 && line <= blockCount() ? line : 0;
    if (declarationLine) {
        QTextEdit::ExtraSelection highlight;
        highlight.cursor = QTextCursor(document()->findBlockByNumber(line - 1));
        if (visualWrap())
            highlight.cursor.movePosition(QTextCursor::EndOfBlock, QTextCursor::KeepAnchor);
        highlight.format.setProperty(QTextFormat::FullWidthSelection, true);
        highlight.format.setBackground(Theme::colors().selection);
        setExtraSelections({highlight});
    } else {
        setExtraSelections({});
    }
    gutter->update();
}

void SourceEditor::locateDeclaration(int line) {
    setDeclarationLine(line);
    if (!declarationLine)
        return;
    reveal(declarationLine - 1);
    setTextCursor(QTextCursor(document()->findBlockByNumber(line - 1)));
    ensureCursorVisible();
    setFocus();
}
