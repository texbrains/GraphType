#include "session.h"

#include <QDeadlineTimer>
#include <QJsonDocument>

Session::Session() {
    QString path = QCoreApplication::applicationDirPath() + "/graphtype";
#ifdef Q_OS_WIN
    path += ".exe";
#endif
    process.start(path, {"--session"});
}

Session::~Session() {
    process.closeWriteChannel();
    if (process.state() != QProcess::NotRunning && !process.waitForFinished(500)) {
        process.kill();
        process.waitForFinished();
    }
}

QJsonObject Session::request(const QJsonObject &message) {
    auto fail = [this](QString error) -> QJsonObject {
        // A late response must not be mistaken for the next request.
        process.kill();
        return {{"ok", false}, {"error", error + " " + QString::fromUtf8(process.readAllStandardError())}};
    };
    if (!process.waitForStarted(3000))
        return fail(tr("Could not start the drawing engine. Check the GraphType folder. %1")
                        .arg(process.errorString()));
    const auto line = QJsonDocument(message).toJson(QJsonDocument::Compact) + '\n';
    if (process.write(line) != line.size())
        return fail(tr("Could not send the command. %1").arg(process.errorString()));

    QDeadlineTimer deadline(5000);
    while (!process.canReadLine()) {
        if (!process.waitForReadyRead(int(deadline.remainingTime())))
            return fail(tr("The drawing engine is not responding. %1").arg(process.errorString()));
    }
    const auto response = QJsonDocument::fromJson(process.readLine()).object();
    if (!response["ok"].isBool())
        return fail(tr("The drawing engine returned an invalid response."));
    return response;
}
