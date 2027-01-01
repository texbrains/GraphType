#pragma once

#include "document_io.h"

#include <QCoreApplication>
#include <QFile>
#include <QFileInfo>
#include <QJsonDocument>
#include <QJsonObject>
#include <QStringList>

namespace PublicationDestination {
enum class Result { Allowed, WrongSuffix, NativeDrawing, ProtectedDrawing, UnsafeDestination };

inline Result check(const QString &filename, const QString &suffix,
                    const QStringList &protectedNativePaths = {}) {
    if (filename.isEmpty() || !filename.isValidUtf16() || filename.contains(QChar::Null))
        return Result::UnsafeDestination;
    for (const auto &protectedFile : protectedNativePaths)
        if (DocumentIo::sameTarget(filename, protectedFile))
            return Result::ProtectedDrawing;

    const QFileInfo info(filename);
    const auto resolved = DocumentIo::canonicalTarget(filename);
    if (resolved.isEmpty() || resolved.startsWith(":/") || (info.isSymLink() && !info.exists())
        || (info.exists() && !info.isFile()))
        return Result::UnsafeDestination;
    // A selected alias may conceal the extension of the actual destination.
    // Never allow any native drawing, including an unrelated one.
    if (filename.endsWith(".gtype", Qt::CaseInsensitive)
        || resolved.endsWith(".gtype", Qt::CaseInsensitive))
        return Result::NativeDrawing;
    if (!filename.endsWith(suffix, Qt::CaseInsensitive)
        || !resolved.endsWith(suffix, Qt::CaseInsensitive))
        return Result::WrongSuffix;

    // A renamed native drawing or a hardlink to an unrelated drawing may
    // have a publishing extension. Only inspect the minimum bytes needed to
    // identify it, and bound reading of JSON-looking files.
    if (info.exists()) {
        QFile existing(filename);
        if (!existing.open(QIODevice::ReadOnly))
            return Result::UnsafeDestination;
        auto prefix = existing.peek(4096);
        if (existing.error() != QFileDevice::NoError || (prefix.isEmpty() && existing.size() > 0))
            return Result::UnsafeDestination;
        if (prefix.startsWith("\xef\xbb\xbf"))
            prefix.remove(0, 3);
        prefix = prefix.trimmed();
        if (prefix.isEmpty() && existing.size() > 4096)
            return Result::UnsafeDestination;
        if (prefix.startsWith('{')) {
            constexpr qint64 maxJson = DocumentIo::maxNativeBytes;
            if (existing.size() > maxJson)
                return Result::UnsafeDestination;
            auto bytes = existing.read(maxJson + 1);
            if (bytes.size() > maxJson || !existing.atEnd() || existing.error() != QFileDevice::NoError)
                return Result::UnsafeDestination;
            if (bytes.startsWith("\xef\xbb\xbf"))
                bytes.remove(0, 3);
            const auto doc = QJsonDocument::fromJson(bytes);
            const auto object = doc.object();
            if (object.value("source").isString() && object.value("objects").isObject())
                return Result::NativeDrawing;
        }
    }
    return Result::Allowed;
}

// Validate the chosen name and the canonical path captured for the atomic
// writer. A later alias change must not redirect an already-open writer.
inline Result checkTarget(const QString &filename, const QString &suffix,
                          const QStringList &protectedNativePaths, const QString &target) {
    auto result = check(filename, suffix, protectedNativePaths);
    if (result != Result::Allowed)
        return result;
    if (target.isEmpty())
        return Result::UnsafeDestination;
    result = check(target, suffix, protectedNativePaths);
    if (result != Result::Allowed)
        return result;
#ifdef Q_OS_WIN
    constexpr auto sensitivity = Qt::CaseInsensitive;
#else
    constexpr auto sensitivity = Qt::CaseSensitive;
#endif
    if (DocumentIo::canonicalTarget(target).compare(target, sensitivity) != 0
        || !DocumentIo::sameTarget(filename, target))
        return Result::UnsafeDestination;
    return Result::Allowed;
}

inline QString message(Result result, const QString &suffix) {
    switch (result) {
    case Result::WrongSuffix:
        return QCoreApplication::translate("PublicationDestination", "Choose a file name ending in %1.").arg(suffix);
    case Result::NativeDrawing:
        return QCoreApplication::translate("PublicationDestination", "Choose a different file. Publishing cannot overwrite a GraphType drawing.");
    case Result::ProtectedDrawing:
        return QCoreApplication::translate("PublicationDestination", "Choose a different file to avoid overwriting the drawing.");
    case Result::UnsafeDestination:
        return QCoreApplication::translate("PublicationDestination", "This output path cannot be verified safely. Choose a different file.");
    case Result::Allowed:
        return {};
    }
    return {};
}
}
