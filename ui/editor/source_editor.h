#pragma once

#include <QPlainTextEdit>

class SourceEditor final : public QPlainTextEdit {
    Q_OBJECT

public:
    explicit SourceEditor(QWidget *parent = nullptr);
    void setDeclarationLine(int line);
    void locateDeclaration(int line);

signals:
    void lineActivated(int line);

private:
    class Gutter;
    void mouseReleaseEvent(QMouseEvent *event) override;
    void resizeEvent(QResizeEvent *event) override;
    void changeEvent(QEvent *event) override;
    void layoutGutter();

    Gutter *gutter;
    int declarationLine = 0;
};
