#include "document_io.h"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QSaveFile>
#include <filesystem>
#include <utility>

namespace DocumentIo {
namespace {
bool equalPath(const QString &a, const QString &b) {
#ifdef Q_OS_WIN
    return a.compare(b, Qt::CaseInsensitive) == 0;
#else
    return a == b;
#endif
}

std::filesystem::path fsPath(const QString &path) {
#ifdef Q_OS_WIN
    return std::filesystem::path(path.toStdWString());
#else
    const auto utf8 = QFile::encodeName(path);
    return std::filesystem::path(utf8.constData());
#endif
}

QString sizeError(qint64 limit) {
    if (limit == maxRecoveryBytes)
        return QCoreApplication::translate("Studio", "The recovery copy exceeds the 72 MiB file size limit.");
    return QCoreApplication::translate("Studio", "The drawing exceeds the 32 MiB file size limit.");
}

Result changed() {
    return {Failure::Changed, QCoreApplication::translate("Studio",
        "The drawing file changed on disk. Save as a different file or reopen the latest drawing.")};
}
}

QString canonicalTarget(const QString &filename) {
    if (filename.isEmpty())
        return {};
    if (filename.startsWith(":/"))
        return filename;
    const QFileInfo info(filename);
    if (info.exists()) {
        if (!info.isFile())
            return {};
        return info.canonicalFilePath();
    }
    if (info.isSymLink())
        return {}; // Never replace a dangling symbolic link.
    const QFileInfo parent(info.absolutePath());
    const auto base = parent.canonicalFilePath();
    return base.isEmpty() || !parent.isDir() ? QString() : QDir(base).filePath(info.fileName());
}

bool sameTarget(const QString &a, const QString &b) {
    if (a.isEmpty() || b.isEmpty())
        return false;
    const auto left = canonicalTarget(a), right = canonicalTarget(b);
    if (!left.isEmpty() && !right.isEmpty() && equalPath(left, right))
        return true;
    if (QFileInfo::exists(a) && QFileInfo::exists(b)) {
        std::error_code error;
        return std::filesystem::equivalent(fsPath(a), fsPath(b), error) && !error;
    }
    return false;
}

bool sameStamp(const Stamp &a, const Stamp &b) {
    return equalPath(a.target, b.target) && a.exists == b.exists && a.digest == b.digest;
}

Result readBytes(const QString &filename, qint64 limit, QByteArray &bytes, Stamp *stamp) {
    const auto target = canonicalTarget(filename);
    if (target.isEmpty())
        return {Failure::Target, QCoreApplication::translate("Studio", "The drawing file path is unavailable.")};
    QFile file(target);
    if (!file.open(QIODevice::ReadOnly))
        return {Failure::Read, file.errorString()};
    if (file.size() > limit)
        return {Failure::TooLarge, sizeError(limit)};
    bytes = file.read(limit + 1);
    if (file.error() != QFileDevice::NoError)
        return {Failure::Read, file.errorString()};
    if (bytes.size() > limit)
        return {Failure::TooLarge, sizeError(limit)};
    if (stamp)
        *stamp = {target, QCryptographicHash::hash(bytes, QCryptographicHash::Sha256), true};
    return {};
}

NativeWrite::NativeWrite(QString filename) : filename(std::move(filename)) {}

Result NativeWrite::observe(Stamp &stamp) const {
    const auto resolved = canonicalTarget(filename);
    if (resolved.isEmpty() || !equalPath(resolved, target))
        return changed();
    if (!QFileInfo::exists(target)) {
        stamp = {target, {}, false};
        return {};
    }
    QByteArray bytes;
    return readBytes(target, maxNativeBytes, bytes, &stamp);
}

Result NativeWrite::prepare() {
    target = canonicalTarget(filename);
    if (target.isEmpty() || target.startsWith(":/"))
        return {Failure::Target, QCoreApplication::translate("Studio", "The drawing file path is unavailable.")};
    lock = std::make_unique<QLockFile>(target + ".graphtype-save.lock");
    // A slow disk or dialog is not evidence that the owning process is stale.
    lock->setStaleLockTime(0);
    if (!lock->tryLock(0))
        return {Failure::Locked, QCoreApplication::translate("Studio",
            "Could not lock the drawing file. Another window may be saving it.")};
    return observe(original);
}

Result NativeWrite::check(const Stamp &expected) const {
    Stamp current;
    const auto result = observe(current);
    if (!result)
        return result;
    return sameStamp(current, expected) ? Result{} : changed();
}

Result NativeWrite::commit(const QByteArray &bytes, Stamp *written) {
    if (bytes.size() > maxNativeBytes)
        return {Failure::TooLarge, sizeError(maxNativeBytes)};
    if (!lock || !lock->isLocked())
        return {Failure::Locked, QCoreApplication::translate("Studio",
            "Could not lock the drawing file. Another window may be saving it.")};
    if (const auto result = check(original); !result)
        return result;
    QSaveFile file(target);
    // Never fall back to truncating the original if atomic replacement fails.
    file.setDirectWriteFallback(false);
    if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size())
        return {Failure::Write, file.errorString()};
    // Detect non-cooperating edits as late as possible before replacement.
    // The lock guarantees this validation for GraphType writers; other tools
    // that ignore it can still race the OS commit itself.
    if (const auto result = check(original); !result)
        return result;
    if (!file.commit())
        return {Failure::Write, file.errorString()};
    if (written)
        *written = {target, QCryptographicHash::hash(bytes, QCryptographicHash::Sha256), true};
    return {};
}
void NativeWrite::release() {
    if (lock)
        lock->unlock();
}

}
