#pragma once

#include <QDateTime>
#include <QJsonArray>
#include <QJsonObject>
#include <QObject>
#include <QPointer>
#include <QSet>
#include <QString>
#include <QTimer>
#include <functional>
#include <optional>
#include <utility>

class QAction;
class QComboBox;
class QDialog;
class QFrame;
class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;
class QWidget;

// Presentation only. Confirmed drawing state and sanitized persistent logs
// remain in Session/the engine. No UI message is written to disk.
class Feedback final : public QObject {
    Q_OBJECT
public:
    enum class Level { Info, Success, Warning, Error };
    struct Entry {
        Level level = Level::Info;
        QString code;
        QString message;
        qint64 objectId = 0;
        int line = 0;
        qint64 revision = -1;
        quint64 request = 0;
        QDateTime time = QDateTime::currentDateTime();
        QString state;
        Entry() = default;
        Entry(Level level, QString code, QString message, qint64 objectId = 0, int line = 0,
              qint64 revision = -1, quint64 request = 0, QDateTime time = QDateTime::currentDateTime(),
              QString state = {})
            : level(level), code(std::move(code)), message(std::move(message)), objectId(objectId),
              line(line), revision(revision), request(request), time(std::move(time)), state(std::move(state)) {}
    };
    Feedback(QWidget *host, QWidget *canvas, QPushButton *indicator,
             QAction *openLogs, QAction *exportLogs);
    void post(Entry entry, bool persistent = false, const QString &file = {});
    void setDrawing(const QJsonArray &details, const QJsonArray &warnings,
                    const QString &publicationError, qint64 revision, bool replaced);
    void setSourceError(std::optional<Entry> entry, bool record = true);
    std::optional<Entry> sourceError() const { return sourceFailure; }
    void revealDrawingIssues();
    void setEngineError(std::optional<Entry> entry);
    void resolve(const QString &code);
    void showCenter();
    void retranslate();
    void position();
    void setLocate(std::function<bool(qint64, int, bool)> callback);
    void setObjectNameResolver(std::function<QString(qint64)> callback);
    void setRetry(std::function<void(const QString &)> callback);
    void setSessionId(quint64 id) { sessionId = id; }
private:
    bool eventFilter(QObject *watched, QEvent *event) override;
    static QString key(const Entry &entry);
    static QString levelName(Level level);
    static QString bounded(QString text, int max);
    QList<Entry> current() const;
    void remember(Entry entry);
    void refresh();
    void refreshCenter();
    void refreshDetail();
    void dismissBanner();
    void toast(const Entry &entry, const QString &file);
    void clearToast();
    void navigate(bool line);
    QWidget *const host;
    QWidget *const canvas;
    QPushButton *const indicator;
    QAction *const openLogs;
    QAction *const exportLogs;
    QFrame *banner;
    QLabel *bannerIcon;
    QLabel *bannerSymbol;
    QLabel *bannerMessage;
    QPushButton *bannerDetails;
    QPushButton *bannerRetry;
    QPushButton *bannerClose;
    QFrame *toastFrame;
    QLabel *toastMessage;
    QPushButton *toastOpen;
    QPushButton *toastClose;
    QTimer toastTimer;
    QString toastFile;
    quint64 sessionId = 0;
    QString bannerKind;
    QString drawingSignature;
    bool drawingDismissed = false;
    bool engineDismissed = false;
    QList<Entry> drawing;
    QList<Entry> history;
    QList<Entry> operations;
    std::optional<Entry> sourceFailure;
    std::optional<Entry> engineFailure;
    QPointer<QDialog> center;
    QComboBox *centerMode = nullptr;
    QComboBox *centerLevel = nullptr;
    QLineEdit *centerSearch = nullptr;
    QTreeWidget *centerList = nullptr;
    QLabel *centerDetail = nullptr;
    QPushButton *locateObject = nullptr;
    QPushButton *locateLine = nullptr;
    QPushButton *copyDetail = nullptr;
    QPushButton *clearHistory = nullptr;
    QPushButton *openLogsButton = nullptr;
    QPushButton *exportLogsButton = nullptr;
    QPushButton *closeCenter = nullptr;
    QList<Entry> shown;
    std::function<bool(qint64, int, bool)> locate;
    std::function<QString(qint64)> nameForId;
    std::function<void(const QString &)> retry;
};
