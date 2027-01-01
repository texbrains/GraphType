#pragma once

#include <QJsonObject>
#include <QLockFile>
#include <QThreadPool>
#include <QTimer>

#include <memory>

// Each window owns a distinct lock, even for two views of the same path.
// A selected copy stays locked from preview until the recovered drawing closes.
class RecoveryFile {
public:
    explicit RecoveryFile(const QString &filename);
    bool claim();
    QString remove();
    const QString filename;

private:
    QLockFile lock;
};

using RecoveryCopy = std::shared_ptr<RecoveryFile>;

class Autosave final : public QObject {
    Q_OBJECT
public:
    explicit Autosave(QString directory);
    ~Autosave() override;
    static QString defaultDirectory();
    QList<RecoveryCopy> available() const;
    void adopt(RecoveryCopy copy, const QJsonObject &contents);
    void update(const QJsonObject &document, const QString &source, const QString &origin);
    void flush();
    // Complete the latest recovery snapshot without pumping the event loop.
    void flushForExit();
    void clear();

signals:
    void scheduled();
    void saved();
    void failed(const QString &reason);

private:
    struct WriteTask;
    QString ensureActive();
    void completed(const std::shared_ptr<WriteTask> &task);
    void retry(const QString &reason);
    QString directory;
    RecoveryCopy active;
    QTimer delay, deadline;
    QJsonObject latest;
    std::shared_ptr<WriteTask> inFlight;
    bool pending = false;
    bool rejectedInput = false;
    QThreadPool worker;
};
