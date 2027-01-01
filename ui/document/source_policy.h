#pragma once

#include <QString>
#include <QStringView>

namespace SourcePolicy {

// The document retains original CRLF bytes; the logical editor view uses LF.
inline QString editorText(QString text) {
    return text.replace("\r\n", "\n");
}

// Keep this policy in sync with syntax::check_source_characters. Invalid
// controls cannot expand an 8 MiB source past the native JSON file budget;
// raw Qt frame/line separators would introduce invisible document structure.
inline bool losslessInput(QStringView text) {
    if (!text.isValidUtf16())
        return false;
    for (qsizetype i = 0; i < text.size(); ++i) {
        const auto ch = text[i].unicode();
        if ((ch < 0x20 && ch != '\t' && ch != '\n' && ch != '\r')
            || ch == 0x2028 || ch == 0x2029 || ch == 0xfdd0 || ch == 0xfdd1
            || (ch == '\r' && (i + 1 == text.size() || text[i + 1] != '\n')))
            return false;
    }
    return true;
}

}
