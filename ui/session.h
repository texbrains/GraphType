#pragma once

#include <QCoreApplication>
#include <QJsonObject>
#include <QThread>

#include <functional>

class Session {
    Q_DECLARE_TR_FUNCTIONS(Session)
    Q_DISABLE_COPY(Session)

public:
    Session();
    ~Session();
    void request(QJsonObject message, std::function<void(QJsonObject)> callback);

private:
    class Engine;
    QThread thread;
    Engine *engine;
    std::function<void(QJsonObject)> pending;
};
