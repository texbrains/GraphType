#pragma once

#include <QCoreApplication>
#include <QJsonObject>
#include <QProcess>

class Session {
    Q_DECLARE_TR_FUNCTIONS(Session)

public:
    Session();
    ~Session();
    QJsonObject request(const QJsonObject &message);

private:
    QProcess process;
};
