#include "session.h"

#include <QJsonDocument>
#include <QProcess>
#include <QTimer>

#include <utility>

class Session::Engine final : public QObject {
public:
    explicit Engine(Session &session) : ui(session) {
        timeout.setSingleShot(true);
        timeout.setTimerType(Qt::PreciseTimer);
        connect(&timeout, &QTimer::timeout, this, [this] {
            if (process.state() == QProcess::Starting)
                startFailed({});
            else
                stopped({});
        });
        connect(&process, &QProcess::started, this, &Engine::send);
        connect(&process, &QProcess::readyReadStandardOutput, this, &Engine::read);
        connect(&process, &QProcess::errorOccurred, this, [this](QProcess::ProcessError error) {
            if (error == QProcess::FailedToStart)
                startFailed(process.errorString());
            else if (error == QProcess::WriteError)
                writeFailed();
            else
                stopped(process.errorString());
        });
        connect(&process, &QProcess::finished, this, [this] { stopped({}); });
    }

    ~Engine() override {
        process.disconnect(this);
        process.closeWriteChannel();
        if (process.state() != QProcess::NotRunning && !process.waitForFinished(500)) {
            process.kill();
            process.waitForFinished();
        }
    }

    void start() {
        QString path = QCoreApplication::applicationDirPath() + "/graphtype";
#ifdef Q_OS_WIN
        path += ".exe";
#endif
        timeout.start(3000);
        process.start(path, {"--session"});
    }

    void request(const QJsonObject &message) {
        if (!failure.isEmpty())
            return complete(failure);
        command = QJsonDocument(message).toJson(QJsonDocument::Compact) + '\n';
        if (process.state() == QProcess::Running)
            send();
    }

private:
    void send() {
        timeout.stop();
        if (command.isEmpty())
            return;
        timeout.start(5000);
        if (process.write(command) != command.size())
            writeFailed();
    }

    void read() {
        // An export can contain entire fonts. Scan each chunk once, and treat progress
        // on the pipe as a response even when the final newline has not arrived.
        const auto chunk = process.readAllStandardOutput();
        const auto end = chunk.indexOf('\n');
        if (command.isEmpty() || (end >= 0 && end != chunk.size() - 1))
            return fail(Session::tr("The drawing engine returned an invalid response."));
        incoming.append(chunk);
        if (end < 0) {
            timeout.start();
            return;
        }
        const auto response = QJsonDocument::fromJson(incoming).object();
        if (!response["ok"].isBool())
            return fail(Session::tr("The drawing engine returned an invalid response."));
        complete(response);
    }

    void startFailed(const QString &error) {
        fail(Session::tr("Could not start the drawing engine. Check the GraphType folder. %1").arg(error));
    }

    void writeFailed() {
        fail(Session::tr("Could not send the command. %1").arg(process.errorString()));
    }

    void stopped(const QString &error) {
        fail(Session::tr("The drawing engine is not responding. %1").arg(error));
    }

    void fail(const QString &error) {
        if (!failure.isEmpty())
            return;
        // A late reply cannot be matched safely, and restarting would lose the drawing.
        timeout.stop();
        const auto detail = QString::fromUtf8(process.readAllStandardError());
        failure = {{"ok", false}, {"error", (error.trimmed() + " " + detail).trimmed()}};
        process.kill();
        if (!command.isEmpty())
            complete(failure);
    }

    void complete(QJsonObject response) {
        timeout.stop();
        command.clear();
        incoming.clear();
        // The QThread object lives on the UI thread and drops queued replies on destruction.
        QMetaObject::invokeMethod(&ui.thread, [session = &ui, response = std::move(response)] {
            std::exchange(session->pending, {})(response);
        }, Qt::QueuedConnection);
    }

    Session &ui;
    QProcess process{this};
    QTimer timeout{this};
    QByteArray command;
    QByteArray incoming;
    QJsonObject failure;
};

Session::Session() : engine(new Engine(*this)) {
    engine->moveToThread(&thread);
    QObject::connect(&thread, &QThread::started, engine, &Engine::start);
    QObject::connect(&thread, &QThread::finished, engine, &QObject::deleteLater);
    thread.start();
}

Session::~Session() {
    thread.quit();
    thread.wait();
}

void Session::request(QJsonObject message, std::function<void(QJsonObject)> callback) {
    Q_ASSERT(!pending);
    pending = std::move(callback);
    QMetaObject::invokeMethod(engine, &Engine::request, Qt::QueuedConnection, std::move(message));
}
