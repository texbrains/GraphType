#include "source_editor.h"

#include <QEvent>
#include <QFontDatabase>
#include <QGuiApplication>
#include <QMouseEvent>
#include <QPainter>
#include <QRegularExpression>
#include <QSyntaxHighlighter>
#include <QTextBlock>

namespace {
const QColor lineHighlight("#ecf2ff");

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
            const auto color = first == '"' ? "#8150a8" : first == '#' ? "#686e7b" : first.isLetter() || first == '_'
                ? "#2354ca" : "#95471f";
            setFormat(match.capturedStart(), match.capturedLength(), QColor(color));
        }
    }
};
}

class SourceEditor::Gutter final : public QWidget {
public:
    explicit Gutter(SourceEditor *editor) : QWidget(editor), source(editor) {}

private:
    void paintEvent(QPaintEvent *) override {
        QPainter painter(this);
        painter.setFont(source->font());
        painter.fillRect(rect(), source->palette().base());
        for (auto block = source->firstVisibleBlock(); block.isValid(); block = block.next()) {
            const auto line = source->cursorRect(QTextCursor(block));
            if (line.top() >= height())
                break;
            const int number = block.blockNumber() + 1;
            const QRect row(0, line.top(), width(), line.height());
            const bool selected = number == source->declarationLine;
            if (selected) {
                painter.fillRect(row, lineHighlight);
                painter.fillRect(0, row.top(), 2, row.height(), QColor("#3265ed"));
            }
            painter.setPen(QColor(selected ? "#2354ca" : "#787f8c"));
            painter.drawText(row.adjusted(0, 0, -8, 0), Qt::AlignRight | Qt::AlignVCenter,
                             QString::number(number));
        }
    }

    SourceEditor *source;
};

SourceEditor::SourceEditor(QWidget *parent) : QPlainTextEdit(parent), gutter(new Gutter(this)) {
    auto mono = QFontDatabase::systemFont(QFontDatabase::FixedFont);
    mono.setFamilies({"Cascadia Mono", "Menlo", "DejaVu Sans Mono", "Consolas", mono.family()});
    setFont(mono);
    setLineWrapMode(NoWrap);
    new DrawingHighlighter(document());

    // Studio blocks editor signals when applying a patch from the engine.
    connect(document(), &QTextDocument::blockCountChanged, this, &SourceEditor::layoutGutter);
    connect(this, &QPlainTextEdit::updateRequest, gutter, qOverload<>(&QWidget::update));
    connect(this, &QPlainTextEdit::cursorPositionChanged, this, [this] {
        // Wait for a click to finish before the properties panel can move the editor.
        if (hasFocus() && !(QGuiApplication::mouseButtons() & Qt::LeftButton))
            emit lineActivated(textCursor().blockNumber() + 1);
    });
    layoutGutter();
}

void SourceEditor::mouseReleaseEvent(QMouseEvent *event) {
    QPlainTextEdit::mouseReleaseEvent(event);
    if (event->button() == Qt::LeftButton && !textCursor().hasSelection())
        emit lineActivated(textCursor().blockNumber() + 1);
}

void SourceEditor::layoutGutter() {
    const int width = fontMetrics().horizontalAdvance(QString::number(qMax(99, blockCount()))) + 18;
    if (viewportMargins().left() != width)
        setViewportMargins(width, 0, 0, 0);
    const auto view = viewport()->geometry();
    gutter->setGeometry(view.left() - width, view.top(), width, view.height());
    gutter->update();
}

void SourceEditor::resizeEvent(QResizeEvent *event) {
    QPlainTextEdit::resizeEvent(event);
    layoutGutter();
}

void SourceEditor::changeEvent(QEvent *event) {
    QPlainTextEdit::changeEvent(event);
    if (event->type() == QEvent::FontChange)
        layoutGutter();
}

void SourceEditor::setDeclarationLine(int line) {
    declarationLine = line > 0 && line <= blockCount() ? line : 0;
    if (declarationLine) {
        QTextEdit::ExtraSelection highlight;
        highlight.cursor = QTextCursor(document()->findBlockByNumber(line - 1));
        highlight.format.setProperty(QTextFormat::FullWidthSelection, true);
        highlight.format.setBackground(lineHighlight);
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
    setTextCursor(QTextCursor(document()->findBlockByNumber(line - 1)));
    ensureCursorVisible();
    setFocus();
}
