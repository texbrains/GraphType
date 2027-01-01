#include "profile.h"

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QJsonDocument>
#include <atomic>
#include <chrono>
#include <mutex>
#include <vector>

namespace Profile {
namespace {
qint64 now() {
    return std::chrono::duration_cast<std::chrono::nanoseconds>(
        std::chrono::steady_clock::now().time_since_epoch()).count();
}
struct Event {
    Key key;
    const char *phase;
    qint64 start, duration, value;
};
class Trace {
public:
    const QString directory = qEnvironmentVariable("GRAPHTYPE_PROFILE_DIR");
    const qint64 pid = QCoreApplication::applicationPid();
    std::atomic<quint64> sessions{0}, inputs{0};
    void append(Event event) {
        const std::scoped_lock lock(mutex);
        // Profiling a desktop session indefinitely is not an unbounded memory sink.
        if (events.size() < 1000000)
            events.push_back(event);
        else
            ++dropped;
    }
    ~Trace() {
        if (directory.isEmpty())
            return;
        QDir().mkpath(directory);
        QFile file(QDir(directory).filePath(QString("qt-%1.jsonl").arg(pid)));
        if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate))
            return;
        for (const auto &event : events) {
            QJsonObject row{{"phase", event.phase}, {"qtPid", pid},
                {"session", qint64(event.key.session)}, {"generation", qint64(event.key.generation)},
                {"request", qint64(event.key.request)}, {"input", qint64(event.key.input)},
                {"frame", event.key.frame}, {"start_ns", event.start}, {"duration_ns", event.duration}};
            if (event.value >= 0)
                row["value"] = event.value;
            file.write(QJsonDocument(row).toJson(QJsonDocument::Compact) + '\n');
        }
        if (dropped)
            file.write(QJsonDocument(QJsonObject{{"phase", "trace_dropped"}, {"qtPid", pid},
                                                  {"value", qint64(dropped)}}).toJson(QJsonDocument::Compact) + '\n');
    }
private:
    std::mutex mutex;
    std::vector<Event> events;
    quint64 dropped = 0;
};
Trace &trace() {
    static Trace state;
    return state;
}
thread_local Key activeKey;
}

bool enabled() {
    return !trace().directory.isEmpty();
}

quint64 newSession() {
    return enabled() ? ++trace().sessions : 0;
}

Key inputKey() {
    Key key;
    if (enabled())
        key.input = ++trace().inputs;
    return key;
}

Key current() {
    return activeKey;
}

Key fromJson(const QJsonObject &object) {
    return {quint64(object["session"].toInteger()), quint64(object["generation"].toInteger()),
            quint64(object["request"].toInteger()), quint64(object["input"].toInteger()),
            object["frame"].toInteger()};
}

QJsonObject toJson(Key key) {
    return {{"qtPid", trace().pid}, {"session", qint64(key.session)}, {"generation", qint64(key.generation)},
            {"request", qint64(key.request)}, {"input", qint64(key.input)}, {"frame", key.frame}};
}

void mark(const char *phase, Key key, qint64 value) {
    if (enabled())
        trace().append({key, phase, now(), 0, value});
}

Scope::Scope(Key key) : active(enabled()) {
    if (active) {
        previous = activeKey;
        activeKey = key;
    }
}

Scope::~Scope() {
    if (active)
        activeKey = previous;
}

Span::Span(const char *name, Key context)
    : key(context), phase(name), started(enabled() ? now() : -1) {}

Span::~Span() {
    finish();
}

void Span::finish(qint64 value) {
    if (started >= 0) {
        trace().append({key, phase, started, now() - started, value});
        started = -1;
    }
}
}
