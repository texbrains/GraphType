#pragma once

#include <QColor>
#include <QObject>

class QApplication;
class QWidget;

namespace Theme {
enum class Mode { Light, Dark, System };

// These are UI roles only. The editable drawing, actual paper and published
// artwork never pick colors from this palette.
struct Colors {
    QColor surface;
    QColor window;
    QColor raised;
    QColor text;
    QColor muted;
    QColor subtle;
    QColor disabled;
    QColor buttonText;
    QColor icon;
    QColor border;
    QColor line;
    QColor borderMuted;
    QColor hover;
    QColor pressed;
    QColor accent;
    QColor primary;
    QColor primaryHover;
    QColor primaryPressed;
    QColor onPrimary;
    QColor focusOutline;
    QColor accentText;
    QColor selection;
    QColor selectionStrong;
    QColor selectionText;
    QColor selectionEdge;
    QColor entrySelectionText;
    QColor input;
    QColor scrollTrack;
    QColor scrollThumb;
    QColor scrollDisabled;
    QColor groupBackground;
    QColor groupText;
    QColor tooltipBg;
    QColor tooltipText;
    QColor codeText;
    QColor codeString;
    QColor codeComment;
    QColor codeFunction;
    QColor codeNumber;
    QColor errorText;
    QColor errorBorder;
    QColor errorBg;
    QColor warningText;
    QColor warningBorder;
    QColor warningBg;
    QColor successText;
    QColor successBorder;
    QColor successBg;
    QColor desk;
    QColor deskDot;
    QColor paperEdge;
    QColor wordmark;
};
const Colors &colors();
QString css(QString rules);
QString key(Mode mode);
Mode modeFromKey(const QString &value);
void setTone(QWidget *widget, const QString &tone);

class Controller final : public QObject {
    Q_OBJECT
public:
    explicit Controller(QApplication &app);
    Mode mode() const { return preference; }
    bool dark() const { return effectiveDark; }
    bool setMode(Mode mode, bool persist = true);

signals:
    void changed();

private:
    void apply(bool force = false);
    QApplication &app;
    Mode preference = Mode::System;
    bool effectiveDark = false;
    bool updating = false;
    bool initialized = false;
};

Controller &controller();
}

void configureApplication(QApplication &app);
