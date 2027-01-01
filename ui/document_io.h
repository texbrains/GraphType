#pragma once

#include <QByteArray>
#include <QLockFile>
#include <QString>
#include <memory>

namespace DocumentIo {
inline constexpr qint64 maxNativeBytes = 32 * 1024 * 1024;
// The recovery envelope contains both confirmed drawing and a separate draft.
// Bound its serialized bytes independently from a published native document.
inline constexpr qint64 maxRecoveryBytes = 72 * 1024 * 1024;

enum class Failure { None, Target, Locked, Read, TooLarge, Changed, Write };
struct Result {
    Failure failure = Failure::None;
    QString error;
    explicit operator bool() const { return failure == Failure::None; }
};

struct Stamp {
    QString target;
    QByteArray digest;
    bool exists = false;
};

QString canonicalTarget(const QString &filename);
bool sameTarget(const QString &a, const QString &b);
bool sameStamp(const Stamp &a, const Stamp &b);
Result readBytes(const QString &filename, qint64 limit, QByteArray &bytes, Stamp *stamp = nullptr);

// One lock spans conflict detection, optional draft application and atomic
// publication. Other GraphType processes targeting the same path cooperate.
class NativeWrite {
public:
    explicit NativeWrite(QString filename);
    Result prepare();
    const Stamp &before() const { return original; }
    Result check(const Stamp &expected) const;
    Result commit(const QByteArray &bytes, Stamp *written = nullptr);
    void release();

private:
    Result observe(Stamp &stamp) const;
    QString filename;
    QString target;
    Stamp original;
    std::unique_ptr<QLockFile> lock;
};
}
