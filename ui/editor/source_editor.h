#pragma once

#include <QMap>
#include <QPlainTextEdit>

class SourceEditor final : public QPlainTextEdit {
    Q_OBJECT

public:
    explicit SourceEditor(QWidget *parent = nullptr);
    void setDeclarationLine(int line);
    void setDiagnosticLine(int line);
    void locateDeclaration(int line);
    QString sourceText() const;
    static QString editorText(QString text);
    static bool losslessInput(QStringView text);
    static QString unsafeInputMessage();
    void syncFromEngine(const QString &text, bool reset);
    void foldAll();
    void unfoldAll();
    bool visualWrap() const;
    void setVisualWrap(bool enabled);

signals:
    void lineActivated(int line);
    void unsafeInput();

private:
    class Gutter;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void keyPressEvent(QKeyEvent *event) override;
    void inputMethodEvent(QInputMethodEvent *event) override;
    void insertFromMimeData(const QMimeData *mime) override;
    QMimeData *createMimeDataFromSelection() const override;
    void resizeEvent(QResizeEvent *event) override;
    void changeEvent(QEvent *event) override;
    void layoutGutter();
    void applyVisualWrap(bool enabled);
    void refreshFolds();
    void applyFolds(bool moveCursor = false);
    bool folded(int start) const;
    void setFolded(int start, bool collapse);
    int enclosingFold(int blockNumber) const;
    void reveal(int blockNumber);
    void toggleFold(int start);

    Gutter *gutter;
    // Zero-based block numbers, inclusive. Ranges only affect presentation.
    QMap<int, int> folds;
    struct FoldAnchor {
        QTextCursor cursor;
        QString heading;
    };
    QMap<int, FoldAnchor> collapsed;
    int declarationLine = 0;
    int diagnosticLine = 0;
    bool updatingFolds = false;
};
