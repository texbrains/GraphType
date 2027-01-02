#pragma once

#include "engine.h"
#include "profile.h"
#include "diagnostics.h"
#include <QSet>
#include <deque>
#include <functional>
#include <optional>

// One queue for edits and compound operations such as apply + save. A Step
// continues its own operation only, even across a nested dialog event loop.
class Session final : public QObject {
    Q_OBJECT
public:
    using Completion = std::function<void(bool)>;
    using Reply = std::function<void(const QJsonObject &)>;
    class Step {
    public:
        bool current() const;
        void request(const QJsonObject &command, Reply reply) const;
        void edit(const QJsonObject &command) const;
        void finish(bool ok) const;
    private:
        friend class Session;
        Step(Session &owner, quint64 id) : session(&owner), number(id) {}
        Session *session;
        quint64 number;
    };
    using Operation = std::function<void(Step)>;
    enum class State { Online, Restoring, Offline };
    enum class Change { Edit, Replace, Restore };

    explicit Session(std::unique_ptr<Engine> backend = makeEngine());
    ~Session() override;
    void setPresenter(std::function<bool(const QJsonObject &)> showFrame);
    void enqueue(Operation start, Completion done = {});
    void submit(QJsonObject command, Completion done = {});
    void drag(QJsonObject command, bool preview);
    void cancelDrag();
    void drawingPreview(QJsonObject command, Reply done);
    void cancelDrawingPreview();
    void restart();

    const QJsonObject &document() const { return confirmed; }
    State state() const { return status; }
    qint64 revision() const { return logRevision; }
    quint64 diagnosticSessionId() const { return logSession; }
    void logOperation(const char *code, const char *level = "info") const {
        Diagnostics::event(code, level, logSession, generation, ticket, logRevision);
    }
    quint64 requestId() const { return ticket; }
    void logUiFailure() const {
        Diagnostics::event("ui.operation_failed", "warning", logSession, generation, ticket, logRevision);
    }
    bool idle() const;
    bool busy() const { return !idle() || dragging || status != State::Online; }
    bool blockGestures() const;

signals:
    void scheduleChanged();
    void interrupted(const QString &reason);
    void problem(const QString &message);
    void requestRejected(const QString &op, const QString &message, int line, bool preview,
                         quint64 request, qint64 revision);
    void committed(const QJsonObject &reply, Session::Change change);
    void previewed(const QJsonObject &command);

private:
    struct Job {
        Operation start;
        Completion done;
    };
    void dispatch();
    void send(const QJsonObject &command, Reply reply);
    void accept(const QJsonObject &command, const QJsonObject &reply, Reply done);
    bool applyFrame(const QJsonObject &reply, bool preview, Change change);
    void disconnectEngine(const QString &reason);
    void restore();

    std::unique_ptr<Engine> engine;
    std::function<bool(const QJsonObject &)> present;
    State status = State::Online;
    bool automaticRetry = true;
    quint64 generation = 1;
    quint64 ticket = 0;
    const quint64 traceSession = Profile::newSession();
    const quint64 logSession = Diagnostics::newSession();
    qint64 logRevision = -1;
    QSet<QString> loggedGeometryWarnings;
    Profile::Key profileRequest;
    Reply response;
    QJsonObject confirmed;
    qint64 serial = 0;
    std::deque<Job> jobs;
    std::deque<QJsonObject> moves;
    quint64 nextJob = 0;
    quint64 active = 0;
    Completion completion;
    bool dragging = false;
    bool processingMove = false;
    bool processingDrawingPreview = false;
    bool restartAfterPreview = false;
    struct PreviewJob { QJsonObject command; Reply done; };
    std::optional<PreviewJob> pendingPreview;
    bool dispatching = false;
};
