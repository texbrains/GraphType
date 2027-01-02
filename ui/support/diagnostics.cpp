#include "diagnostics.h"

#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QLockFile>
#include <QStandardPaths>
#include <QRegularExpression>
#include <atomic>
#include <condition_variable>
#include <deque>
#include <filesystem>
#include <mutex>
#include <thread>
#include <utility>

namespace Diagnostics {
namespace {
constexpr int fileCount = 5;
constexpr size_t queueLimit = 512;
constexpr qint64 maximumFileLimit = 5 * 1024 * 1024;
QString logPath(const QString &root, int index) {
    return QDir(root).filePath(QString("events-%1.jsonl").arg(index));
}

bool safeLogFile(const QFileInfo &info) {
    if (info.isSymLink() || (info.exists() && !info.isFile()))
        return false;
    if (!info.exists())
        return true;
    std::error_code error;
    const auto links = std::filesystem::hard_link_count(
        std::filesystem::path(info.absoluteFilePath().toStdU16String()), error);
    return !error && links == 1;
}

bool validRow(const QJsonObject &row) {
    static const QRegularExpression code("^[a-z0-9_.]{1,96}$");
    const auto level = row["level"].toString();
    return code.match(row["event"].toString()).hasMatch() &&
           (level == "info" || level == "warning" || level == "error") &&
           QDateTime::fromString(row["time"].toString(), Qt::ISODateWithMs).isValid() &&
           row["pid"].isDouble();
}

struct Record {
    const char *code;
    const char *level;
    qint64 session, generation, request, revision, objectId, line;
    QDateTime time;
};

QByteArray encode(const Record &record, qint64 dropped = 0) {
    QJsonObject row{{"time", record.time.toString(Qt::ISODateWithMs)}, {"pid", QCoreApplication::applicationPid()},
                    {"event", record.code}, {"level", record.level}};
    if (record.session)
        row["session"] = record.session;
    if (record.generation)
        row["generation"] = record.generation;
    if (record.request)
        row["request"] = record.request;
    if (record.revision >= 0)
        row["revision"] = record.revision;
    if (record.objectId > 0)
        row["objectId"] = record.objectId;
    if (record.line > 0)
        row["line"] = record.line;
    if (dropped)
        row["dropped"] = dropped;
    return QJsonDocument(row).toJson(QJsonDocument::Compact) + '\n';
}

// Every application window owns a writer thread; a short filesystem lock
// serializes batches and rotations across independent Studio processes.
class Writer {
public:
    ~Writer() { stop(); }

    void start(const QString &root, qint64 limit) {
        stop();
        directory = root;
        fileLimit = qBound(qint64(512), limit, maximumFileLimit);
        if (root.isEmpty())
            return;
        active = true;
        worker = std::thread([this] { run(); });
    }

    void stop() {
        {
            std::lock_guard lock(mutex);
            active = false;
        }
        ready.notify_one();
        if (worker.joinable())
            worker.join();
    }

    void enqueue(Record record) {
        if (!active)
            return;
        {
            std::lock_guard lock(mutex);
            if (!active)
                return;
            if (queue.size() < queueLimit)
                queue.push_back(std::move(record));
            else
                ++dropped;
        }
        ready.notify_one();
    }

    QString directory;
    qint64 fileLimit = maximumFileLimit;

private:
    bool rotate() const {
        for (int i = fileCount - 1; i >= 0; --i) {
            const QFileInfo current(logPath(directory, i));
            // Never follow a link or write into a directory with a reserved name.
            if (!safeLogFile(current))
                return false;
        }
        const auto oldest = logPath(directory, fileCount - 1);
        if (QFileInfo::exists(oldest) && !QFile::remove(oldest))
            return false;
        for (int i = fileCount - 2; i >= 0; --i) {
            const auto from = logPath(directory, i);
            if (QFileInfo::exists(from) && !QFile::rename(from, logPath(directory, i + 1)))
                return false;
        }
        return true;
    }

    qint64 writeBatch(const std::deque<QByteArray> &lines) const {
        const auto filename = logPath(directory, 0);
        QFile file(filename);
        qint64 used = 0;
        auto open = [&] {
            QFileInfo info(filename);
            if (!safeLogFile(info))
                return false;
            used = info.size();
            if (used > 0) {
                QFile existing(filename);
                if (!existing.open(QIODevice::ReadOnly) ||
                    !validRow(QJsonDocument::fromJson(existing.readLine(4096)).object()))
                    return false;
            }
            return file.open(QIODevice::WriteOnly | QIODevice::Append);
        };
        if (!open())
            return qint64(lines.size());
        qint64 remaining = qint64(lines.size());
        for (const auto &line : lines) {
            if (line.size() > fileLimit)
                return remaining;
            if (used + line.size() > fileLimit) {
                if (!file.flush())
                    return remaining;
                file.close();
                if (!rotate() || !open())
                    return remaining;
            }
            if (file.write(line) != line.size())
                return remaining;
            used += line.size();
            --remaining;
        }
        return file.flush() ? 0 : qint64(lines.size());
    }

    void run() {
        qint64 lost = 0;
        for (;;) {
            std::deque<Record> batch;
            {
                std::unique_lock lock(mutex);
                ready.wait(lock, [this] { return !active || !queue.empty() || dropped; });
                if (queue.empty() && !dropped && !active)
                    break;
                batch.swap(queue);
                lost += std::exchange(dropped, 0);
            }
            QLockFile lock(QDir(directory).filePath("events.lock"));
            // A busy/unwritable log directory cannot block editing or file IO.
            if (!QDir().mkpath(directory) || !lock.tryLock(0)) {
                lost += qint64(batch.size());
                continue;
            }
            std::deque<QByteArray> lines;
            if (lost)
                lines.push_back(encode({"log.events_dropped", "warning", 0, 0, 0, -1, -1, -1,
                                        QDateTime::currentDateTimeUtc()}, lost));
            for (const auto &record : batch)
                lines.push_back(encode(record));
            const auto failed = writeBatch(lines);
            lost = failed == qint64(lines.size()) ? lost + qint64(batch.size()) : failed;
        }
    }

    std::atomic<bool> active{false};
    std::mutex mutex;
    std::condition_variable ready;
    std::deque<Record> queue;
    qint64 dropped = 0;
    std::thread worker;
};

Writer &writer() {
    static Writer instance;
    return instance;
}
std::atomic<quint64> sessions{0};
}

QString directory() {
    const auto path = QStandardPaths::writableLocation(QStandardPaths::AppLocalDataLocation);
    return path.isEmpty() ? QString() : QDir(path).filePath("logs");
}

void start(const QString &root, qint64 fileLimit) {
    writer().start(root, fileLimit);
}

void stop() {
    writer().stop();
}

quint64 newSession() {
    return ++sessions;
}

const char *geometryEvent(QStringView reason) {
    static constexpr std::pair<const char *, const char *> known[] = {
        {"unstable", "geometry.unstable"}, {"coincident", "geometry.coincident"},
        {"no_intersection", "geometry.no_intersection"}, {"no_tangent", "geometry.no_tangent"},
        {"degenerate", "geometry.degenerate"}, {"not_right", "geometry.not_right"},
        {"coordinate_range", "numeric.coordinate_range"},
        {"undefined_variable", "numeric.undefined_variable"}, {"domain", "numeric.domain"},
        {"division_by_zero", "numeric.division_by_zero"}, {"non_finite", "numeric.non_finite"},
        {"budget", "numeric.budget"}, {"plot_budget", "numeric.plot_budget"},
        {"plot_unresolved", "numeric.plot_unresolved"}, {"plot_undefined", "numeric.plot_undefined"},
        {"curve_operation_failed","geometry.curve_operation_failed"},{"curve_operation_undefined","geometry.curve_operation_undefined"},{"locus_sampled","geometry.locus_sampled"},{"region_budget","geometry.region_budget"}, {"region_precision","geometry.region_precision"},
        {"region_domain","geometry.region_domain"}, {"region_undefined","geometry.region_undefined"}, {"region_unresolved","geometry.region_unresolved"}, {"region_underresolved","geometry.region_underresolved"}, {"region_empty","geometry.region_empty"},
        {"path_degenerate","geometry.path_degenerate"}, {"path_undefined","geometry.path_undefined"},
        {"conic_parameters","numeric.conic_parameters"}, {"conic_uncertain","numeric.conic_uncertain"},
        {"conic_whole_plane","numeric.conic_whole_plane"}, {"implicit_unresolved","numeric.implicit_unresolved"},
        {"plot_empty", "numeric.plot_empty"}, {"plot_outside_domain", "numeric.plot_outside_domain"},
        {"coordinates_undefined", "numeric.coordinates_undefined"},
        {"derived_geometry_undefined", "geometry.derived_undefined"}};
    for (const auto &[name, eventCode] : known)
        if (reason == QLatin1StringView(name)) return eventCode;
    if (reason == QLatin1StringView("measurement_undefined")) return "geometry.measurement_undefined";
    return nullptr;
}

void event(const char *code, const char *level, quint64 session, quint64 generation, quint64 request, qint64 revision, qint64 objectId, qint64 line) {
    writer().enqueue({code, level, qint64(session), qint64(generation), qint64(request), revision, objectId, line,
                      QDateTime::currentDateTimeUtc()});
}

bool bundle(QByteArray &bytes) {
    bytes.clear();
    const auto &root = writer().directory;
    if (root.isEmpty() || !QDir(root).exists())
        return false;
    QLockFile lock(QDir(root).filePath("events.lock"));
    if (!lock.tryLock(0))
        return false;
    // Oldest first. Exclude any malformed/partial line and unknown fields.
    for (int i = fileCount - 1; i >= 0; --i) {
        const auto filename = logPath(root, i);
        const QFileInfo info(filename);
        if (!info.exists())
            continue;
        if (!safeLogFile(info) || info.size() > maximumFileLimit)
            return false;
        QFile file(filename);
        if (!file.open(QIODevice::ReadOnly))
            return false;
        while (!file.atEnd()) {
            const auto line = file.readLine(4096);
            if (!line.endsWith('\n'))
                continue;
            const auto row = QJsonDocument::fromJson(line).object();
            if (!validRow(row))
                continue;
            QJsonObject filtered;
            for (const auto key : {"event", "level", "time", "pid", "session", "generation", "request", "revision", "objectId", "line", "dropped"})
                if (row.contains(key) && (row[key].isDouble() ||
                    QStringView(u"event") == QLatin1StringView(key) ||
                    QStringView(u"level") == QLatin1StringView(key) ||
                    QStringView(u"time") == QLatin1StringView(key)))
                    filtered.insert(key, row[key]);
            bytes += QJsonDocument(filtered).toJson(QJsonDocument::Compact) + '\n';
        }
        if (file.error() != QFileDevice::NoError)
            return false;
    }
    return !bytes.isEmpty();
}
}
