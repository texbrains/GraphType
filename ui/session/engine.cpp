#include "engine.h"
#include "profile.h"
#include "diagnostics.h"

#include <QCoreApplication>
#include <QJsonDocument>
#include <QProcess>
#include <QThread>
#include <QTimer>

namespace {
// Each process owns its timer and buffers. No event from a retiring process
// can consume the next generation's command or complete its request.
class Channel final : public QObject {
    Q_OBJECT

public:
    Channel(const QString &program, const QStringList &arguments, int responseTimeoutMs)
        : responseTimeout(responseTimeoutMs) {
        process.setProgram(program);
        process.setArguments(arguments);
        timeout.setSingleShot(true);
        timeout.setTimerType(Qt::PreciseTimer);
        connect(&timeout, &QTimer::timeout, this, [this] {
            if (process.state() == QProcess::Starting)
                startFailed({});
            else
                stopped({});
        });
        connect(&process, &QProcess::started, this, &Channel::write);
        connect(&process, &QProcess::readyReadStandardError, this, &Channel::drainError);
        connect(&process, &QProcess::readyReadStandardOutput, this, &Channel::read);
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

    ~Channel() override {
        process.disconnect(this);
        process.closeWriteChannel();
        if (process.state() != QProcess::NotRunning && !process.waitForFinished(500)) {
            process.kill();
            process.waitForFinished();
        }
    }

    void send(quint64 request, const QJsonObject &message) {
        if (failed)
            return;
        Q_ASSERT(command.isEmpty());
        current = request;
        if (Profile::enabled())
            profileKey = Profile::fromJson(message["_profile"].toObject());
        Profile::Span encode("qt_request_json", profileKey);
        command = QJsonDocument(message).toJson(QJsonDocument::Compact) + '\n';
        encode.finish(command.size());
        if (process.state() == QProcess::NotRunning) {
            timeout.start(3000);
            process.start();
        } else {
            write();
        }
    }

signals:
    void received(quint64 request, const QJsonObject &response);
    void disconnected(const QString &reason);

private:
    void write() {
        if (failed)
            return;
        timeout.start(responseTimeout);
        Profile::mark("ipc_write_start", profileKey, command.size());
        if (process.write(command) != command.size())
            writeFailed();
        Profile::mark("ipc_write_end", profileKey, command.size());
    }

    void read() {
        if (failed)
            return;
        // An export can contain entire fonts. Scan each chunk once, and treat progress
        // on the pipe as a response even when the final newline has not arrived.
        const auto chunk = process.readAllStandardOutput();
        if (incoming.isEmpty())
            Profile::mark("ipc_first_byte", profileKey, chunk.size());
        const auto end = chunk.indexOf('\n');
        if (command.isEmpty() || (end >= 0 && end != chunk.size() - 1))
            return fail(Engine::tr("The drawing engine returned an invalid response."));
        incoming.append(chunk);
        if (end < 0) {
            timeout.start();
            return;
        }
        Profile::mark("ipc_reply_bytes", profileKey, incoming.size());
        Profile::Span decode("qt_reply_json", profileKey);
        const auto response = QJsonDocument::fromJson(incoming).object();
        decode.finish(incoming.size());
        if (!response["ok"].isBool() || (!response["ok"].toBool() && !response["error"].isString()))
            return fail(Engine::tr("The drawing engine returned an invalid response."));
        timeout.stop();
        command.clear();
        incoming.clear();
        if (Profile::enabled())
            profileKey.frame = response["serial"].toInteger();
        Profile::mark("ipc_worker_emit", profileKey);
        emit received(current, response);
    }

    void drainError() {
        // Keep a bounded tail for the existing on-screen error; never log raw stderr.
        constexpr qsizetype limit = 16 * 1024;
        const auto chunk = process.readAllStandardError();
        stderrTail += chunk.right(limit);
        if (stderrTail.size() > limit)
            stderrTail = stderrTail.right(limit);
    }

    void startFailed(const QString &error) {
        Diagnostics::event("engine.start_failed", "error");
        fail(Engine::tr("Could not start the drawing engine. Check the GraphType folder. %1").arg(error));
    }

    void writeFailed() {
        Diagnostics::event("engine.write_failed", "error");
        fail(Engine::tr("Could not send the command. %1").arg(process.errorString()));
    }

    void stopped(const QString &error) {
        fail(Engine::tr("The drawing engine is not responding. %1").arg(error));
    }

    void fail(const QString &error) {
        if (failed)
            return;
        // Both errorOccurred and finished can report the same exit, even at idle.
        failed = true;
        timeout.stop();
        drainError();
        const auto detail = QString::fromUtf8(stderrTail);
        process.kill();
        emit disconnected((error.trimmed() + " " + detail).trimmed());
    }

    QProcess process{this};
    QTimer timeout{this};
    const int responseTimeout;
    quint64 current = 0;
    Profile::Key profileKey;
    QByteArray command;
    QByteArray incoming;
    QByteArray stderrTail;
    bool failed = false;
};

class ProcessEngine final : public Engine {
public:
    ProcessEngine(const QString &path, const QStringList &args, int timeout)
        : program(path), arguments(args), responseTimeout(timeout) {
        worker.start();
    }

    ~ProcessEngine() override {
        worker.quit();
        worker.wait();
    }

    void send(quint64 generation, quint64 request, const QJsonObject &command) override {
        if (generation < active)
            return;
        if (!channel || generation != active) {
            if (channel)
                channel->deleteLater();
            active = generation;
            channel = new Channel(program, arguments, responseTimeout);
            channel->moveToThread(&worker);
            connect(&worker, &QThread::finished, channel, &QObject::deleteLater);
            connect(channel, &Channel::received, this, [this, generation](quint64 id, const QJsonObject &result) {
                if (generation == active)
                    emit reply(generation, id, result);
            });
            connect(channel, &Channel::disconnected, this, [this, generation](const QString &reason) {
                if (generation == active)
                    emit lost(generation, reason);
            });
        }
        QMetaObject::invokeMethod(channel, &Channel::send, Qt::QueuedConnection, request, command);
    }

private:
    const QString program;
    const QStringList arguments;
    const int responseTimeout;
    QThread worker;
    Channel *channel = nullptr;
    quint64 active = 0;
};
}

std::unique_ptr<Engine> makeEngine() {
    QString path = QCoreApplication::applicationDirPath() + "/graphtype";
#ifdef Q_OS_WIN
    path += ".exe";
#endif
    return makeEngine(path, {"--session"}, 5000);
}

std::unique_ptr<Engine> makeEngine(const QString &program, const QStringList &arguments, int responseTimeoutMs) {
    return std::make_unique<ProcessEngine>(program, arguments, responseTimeoutMs);
}

#include "engine.moc"
