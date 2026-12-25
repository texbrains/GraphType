#include "session.h"

#include <QCoreApplication>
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
        return fail("无法启动绘图引擎，请检查 GraphType 目录中的 graphtype 程序。" + process.errorString());
    const auto line = QJsonDocument(message).toJson(QJsonDocument::Compact) + '\n';
    if (process.write(line) != line.size())
        return fail("发送命令失败。" + process.errorString());

    QDeadlineTimer deadline(5000);
    while (!process.canReadLine()) {
        if (!process.waitForReadyRead(int(deadline.remainingTime())))
            return fail("绘图引擎无响应。" + process.errorString());
    }
    const auto response = QJsonDocument::fromJson(process.readLine()).object();
    if (!response["ok"].isBool())
        return fail("绘图引擎返回了无法读取的数据。");
    return response;
}
