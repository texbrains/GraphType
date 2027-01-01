#include "test_helpers.h"
#include "file_association.h"

#include <QDir>
#include <QFileInfo>
#include <algorithm>
#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#include <windows.h>
#include <shellapi.h>
#endif

void checkFileAssociation() {
    // Deliberately test the complete write plan without altering any of the
    // machine's actual associations, in CI or on a developer workstation.
    const auto executable = QDir::temp().filePath("GraphType 测试 workspace/GraphTypeStudio.exe");
    const auto native = QDir::toNativeSeparators(executable);
    const auto expected = QStringLiteral("\"%1\" \"%2\"").arg(native, "%1");
    const auto fresh = FileAssociation::registrationValues(executable, false);
    const auto existing = FileAssociation::registrationValues(executable, true);
    auto contains = [](const auto &values, const QString &key, const QString &name,
                       const QString &value, bool none = false) {
        return std::ranges::any_of(values, [&](const auto &entry) {
            return entry.key == key && entry.name == name && entry.value == value && entry.none == none;
        });
    };
    const QString classes = "Software\\Classes\\";
    const QString id = "TeXBrains.GraphType.Drawing";
    check(contains(fresh, classes + id + "\\shell\\open\\command", {}, expected),
          "Association open command must quote Unicode paths and the filename argument independently");
    check(contains(fresh, classes + id + "\\DefaultIcon", {}, QString("\"%1\",-101").arg(native)),
          "Drawing association must use the application icon");
    check(contains(fresh, classes + "Applications\\GraphTypeStudio.exe\\DefaultIcon", {},
                   QString("\"%1\",-101").arg(native))
          && contains(fresh, classes + id + "\\Application", "ApplicationIcon",
                      QString("\"%1\",-101").arg(native)),
          "Drawing and application icons must be identical");
    check(contains(existing, classes + ".gtype\\OpenWithProgids", id, {}, true),
          "Open With registration missing for existing associations");
    check(contains(fresh, classes + ".gtype", {}, id)
              && !contains(existing, classes + ".gtype", {}, id)
              && fresh.size() == existing.size() + 1,
          "Association fallback would replace an existing default");
    for (const auto &entry : fresh)
        check(entry.key.startsWith("Software\\") && !entry.key.contains("UserChoice", Qt::CaseInsensitive),
              "Association registration must not write UserChoice or machine-wide keys");
#ifdef Q_OS_WIN
    check(FileAssociation::supported(), "Windows association marked unsupported");
    const auto editor = QDir(QCoreApplication::applicationDirPath()).filePath("GraphTypeStudio.exe");
    check(QFileInfo::exists(editor), "GraphTypeStudio is required for native file icon testing");
    {
        // Extract the resource without launching Explorer or changing file associations.
        HICON icon = nullptr;
        const auto path = QDir::toNativeSeparators(editor).toStdWString();
        const auto count = ExtractIconExW(path.c_str(), -101, &icon, nullptr, 1);
        check(count == 1 && icon, "Missing shared native application icon resource");
        DestroyIcon(icon);
    }
#else
    check(!FileAssociation::supported(), "Unsupported desktop association advertised as available");
#endif
}
