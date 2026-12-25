#pragma once

#include <QJsonObject>
#include <QProcess>

class Session {
public:
    Session();
    ~Session();
    QJsonObject request(const QJsonObject &message);

private:
    QProcess process;
};
