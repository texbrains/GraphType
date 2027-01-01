#include "engine.h"

#include <QCoreApplication>
#include <QEventLoop>
#include <QJsonDocument>
#include <QQueue>
#include <QThread>
#include <QTimer>

#include <iostream>
#include <string>

namespace {
// Run this executable as a child so the tests exercise real pipes and process events.
int child() {
    std::string line;
    while (std::getline(std::cin, line)) {
        const auto message = QJsonDocument::fromJson(QByteArray::fromStdString(line)).object();
        const auto op = message["op"].toString();
        if (op == "exit")
            return 1;
        if (op == "stall") {
            std::cout << "{\"ok\":" << std::flush;
            QThread::sleep(5);
        } else if (op == "malformed") {
            std::cout << "{\"ok\":1}\n" << std::flush;
        } else if (op == "stderrFlood") {
            std::cerr << std::string(1024 * 1024, 'e') << std::flush;
            std::cout << "{\"ok\":true}\n" << std::flush;
        } else if (op == "chunks") {
            // Total transfer time exceeds the timeout, but every chunk makes progress.
            std::cout << "{\"ok\":true,\"text\":\"" << std::flush;
            for (int i = 0; i < 6; ++i) {
                QThread::msleep(220);
                std::cout << std::string(32768, 'x') << std::flush;
            }
            std::cout << "\"}\n" << std::flush;
        } else {
            std::cout << "{\"ok\":true}\n" << std::flush;
            if (op == "idleExit")
                return 0;
        }
    }
    return 0;
}

struct Event {
    quint64 generation;
    quint64 request;
    QJsonObject response;
    QString error;
};

class Probe {
public:
    explicit Probe(std::unique_ptr<Engine> backend) : engine(std::move(backend)) {
        QObject::connect(engine.get(), &Engine::reply, &loop,
                         [this](quint64 generation, quint64 request, const QJsonObject &response) {
            events.enqueue({generation, request, response, {}});
            loop.quit();
        });
        QObject::connect(engine.get(), &Engine::lost, &loop, [this](quint64 generation, const QString &error) {
            events.enqueue({generation, 0, {}, error});
            loop.quit();
        });
    }

    QJsonObject request(quint64 generation, quint64 id, const QJsonObject &message) {
        engine->send(generation, id, message);
        const auto event = next();
        if (event.generation != generation || event.request != id || !event.error.isEmpty())
            qFatal("Unexpected engine response: %s", qPrintable(event.error));
        return event.response;
    }

    void expectLoss(quint64 generation) {
        const auto event = next();
        if (event.generation != generation || event.error.isEmpty() || !event.response.isEmpty())
            qFatal("Expected one failure for the current generation");
    }

    std::unique_ptr<Engine> engine;

private:
    Event next() {
        if (events.isEmpty()) {
            QTimer guard;
            QObject::connect(&guard, &QTimer::timeout, [] { qFatal("Timed out waiting for engine event"); });
            guard.start(10000);
            loop.exec();
        }
        return events.dequeue();
    }

    QQueue<Event> events;
    QEventLoop loop;
};

void checkRust() {
    Probe probe(makeEngine());
    const QString source = "A=(1,2) # 中文";
    const QJsonObject inspect{{"op", "inspect"}};
    const auto applied = probe.request(1, 1, {{"op", "apply"}, {"source", source}});
    if (!applied["ok"].toBool() || !applied["reset"].toBool())
        qFatal("The sibling Rust engine did not accept the initial drawing");
    const auto invalid = probe.request(1, 2, {{"op", "apply"}, {"source", "B=(1,"}});
    if (invalid["ok"].toBool() || !invalid["error"].isString())
        qFatal("A rejected edit must return a diagnostic");
    if (probe.request(1, 3, inspect)["document"].toObject()["source"] != source)
        qFatal("A rejected edit must keep the current engine alive");
    if (probe.request(2, 4, inspect)["document"].toObject()["source"] != "")
        qFatal("A new generation must start an independent process");
}

void checkFailures() {
    const auto executable = QCoreApplication::applicationFilePath();
    Probe missing(makeEngine(executable + ".missing", {}, 1000));
    missing.engine->send(1, 1, {{"op", "inspect"}});
    missing.expectLoss(1);

    Probe probe(makeEngine(executable, {"--child"}, 1000));
    quint64 generation = 1;
    for (const auto *op : {"exit", "malformed", "stall"}) {
        probe.engine->send(generation, 1, {{"op", op}});
        probe.expectLoss(generation++);
    }
    const auto response = probe.request(generation, 2, {{"op", "chunks"}});
    if (response["text"].toString() != QString(6 * 32768, 'x'))
        qFatal("Progress on a large response did not preserve the full JSON line");
    if (!probe.request(generation, 3, {{"op", "stderrFlood"}})["ok"].toBool())
        qFatal("A noisy engine must not block the protocol");
    probe.request(generation, 4, {{"op", "idleExit"}});
    probe.expectLoss(generation++);

    // Retire an in-flight generation before the event loop delivers its reply.
    probe.engine->send(generation, 4, {{"op", "idleExit"}});
    ++generation;
    if (!probe.request(generation, 5, {{"op", "echo"}})["ok"].toBool())
        qFatal("A late event from the previous process affected the replacement");
}
}

int main(int argc, char **argv) {
    QCoreApplication app(argc, argv);
    if (app.arguments().contains("--child"))
        return child();
    checkRust();
    checkFailures();
    qInfo("GraphType engine transport passed");
}
