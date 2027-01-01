#pragma once

#include <QJsonObject>

// Opt-in process-local trace. All timestamps use the same steady Qt-process
// clock; Rust reports durations separately. No trace fields reach the document.
namespace Profile {
struct Key {
    quint64 session = 0;
    quint64 generation = 0;
    quint64 request = 0;
    quint64 input = 0;
    qint64 frame = 0;
};

bool enabled();
quint64 newSession();
Key inputKey();
Key current();
Key fromJson(const QJsonObject &object);
QJsonObject toJson(Key key);
void mark(const char *phase, Key key = current(), qint64 value = -1);

class Scope {
public:
    explicit Scope(Key key);
    ~Scope();
    Scope(const Scope &) = delete;
    Scope &operator=(const Scope &) = delete;
private:
    Key previous;
    bool active;
};

class Span {
public:
    explicit Span(const char *phase, Key key = current());
    ~Span();
    Span(const Span &) = delete;
    Span &operator=(const Span &) = delete;
    void finish(qint64 value = -1);
private:
    Key key;
    const char *phase;
    qint64 started;
};
}
