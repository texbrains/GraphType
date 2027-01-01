#pragma once

#include <QJsonObject>
#include <QObject>
#include <QStringList>
#include <memory>

class Engine : public QObject {
    Q_OBJECT

public:
    using QObject::QObject;
    // The caller serializes requests. A new generation starts a fresh process.
    virtual void send(quint64 generation, quint64 request, const QJsonObject &command) = 0;

signals:
    void reply(quint64 generation, quint64 request, const QJsonObject &response);
    void lost(quint64 generation, const QString &reason);
};

std::unique_ptr<Engine> makeEngine();
std::unique_ptr<Engine> makeEngine(const QString &program, const QStringList &arguments, int responseTimeoutMs);
