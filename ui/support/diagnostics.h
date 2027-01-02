#pragma once

#include <QByteArray>
#include <QString>

// Operational logs are local, bounded and independent of the optional profiler.
// Only fixed, developer-defined event codes and numerical context are accepted;
// never pass document content, paths, localized errors or engine stderr here.
namespace Diagnostics {
QString directory();
void start(const QString &directory, qint64 fileLimit = 5 * 1024 * 1024);
void stop();
quint64 newSession();
const char *geometryEvent(QStringView reason);
void event(const char *code, const char *level = "info", quint64 session = 0,
           quint64 generation = 0, quint64 request = 0, qint64 revision = -1,
           qint64 objectId = -1, qint64 line = -1);
// Collect persisted logs as JSONL. False means a busy or unreadable log store.
bool bundle(QByteArray &bytes);
}
