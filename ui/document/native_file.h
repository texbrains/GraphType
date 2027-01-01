#pragma once

#include <QString>

namespace NativeFile {
inline bool nativeFile(const QString &filename) {
    return filename.endsWith(".gtype", Qt::CaseInsensitive);
}
}
