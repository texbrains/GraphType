#include "file_association.h"

#include <QCoreApplication>
#include <QDir>
#include <QFileInfo>
#include <string>

#ifdef Q_OS_WIN
#ifndef NOMINMAX
#define NOMINMAX
#endif
#ifndef WIN32_LEAN_AND_MEAN
#define WIN32_LEAN_AND_MEAN
#endif
#include <windows.h>
#include <shlobj.h>
#endif

namespace FileAssociation {
namespace {
const QString progId = QStringLiteral("TeXBrains.GraphType.Drawing");
const QString classes = QStringLiteral("Software\\Classes\\");
const QString capabilities = QStringLiteral("Software\\TeXBrains\\GraphType\\Capabilities");

QString quoted(const QString &path) {
    return QStringLiteral("\"%1\"").arg(QDir::toNativeSeparators(path));
}

#ifdef Q_OS_WIN
// Treat unreadable or malformed association metadata conservatively: do not
// replace it. Read the merged classes view, but write only the current user.
bool choiceExists() {
    HKEY key = nullptr;
    const auto error = RegOpenKeyExW(HKEY_CURRENT_USER,
        L"Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\FileExts\\.gtype\\UserChoice",
        0, KEY_QUERY_VALUE, &key);
    if (key)
        RegCloseKey(key);
    return error != ERROR_FILE_NOT_FOUND && error != ERROR_PATH_NOT_FOUND;
}

bool hasOtherDefault() {
    HKEY key = nullptr;
    const auto opened = RegOpenKeyExW(HKEY_CLASSES_ROOT, L".gtype", 0, KEY_QUERY_VALUE, &key);
    if (opened == ERROR_FILE_NOT_FOUND || opened == ERROR_PATH_NOT_FOUND)
        return false;
    if (opened != ERROR_SUCCESS)
        return true;
    DWORD bytes = 0, type = 0;
    auto result = RegQueryValueExW(key, nullptr, nullptr, &type, nullptr, &bytes);
    if (result != ERROR_SUCCESS) {
        RegCloseKey(key);
        return result != ERROR_FILE_NOT_FOUND;
    }
    if ((type != REG_SZ && type != REG_EXPAND_SZ) || bytes > 65536 || bytes % sizeof(wchar_t)) {
        RegCloseKey(key);
        return true;
    }
    // RegQueryValueExW does not guarantee a terminating null.
    std::wstring text(bytes / sizeof(wchar_t) + 1, L'\0');
    result = RegQueryValueExW(key, nullptr, nullptr, &type,
                             reinterpret_cast<BYTE *>(text.data()), &bytes);
    RegCloseKey(key);
    if (result != ERROR_SUCCESS)
        return true;
    const auto current = QString::fromWCharArray(text.c_str());
    return !current.isEmpty() && current.compare(progId, Qt::CaseInsensitive) != 0;
}

LSTATUS writeValue(const RegistryValue &value) {
    HKEY key = nullptr;
    const auto path = value.key.toStdWString();
    const auto name = value.name.toStdWString();
    auto result = RegCreateKeyExW(HKEY_CURRENT_USER, path.c_str(), 0, nullptr, REG_OPTION_NON_VOLATILE,
                                  KEY_SET_VALUE, nullptr, &key, nullptr);
    if (result != ERROR_SUCCESS)
        return result;
    const auto text = value.value.toStdWString();
    result = RegSetValueExW(key, name.empty() ? nullptr : name.c_str(), 0,
                            value.none ? REG_NONE : REG_SZ,
                            value.none ? nullptr : reinterpret_cast<const BYTE *>(text.c_str()),
                            value.none ? 0 : DWORD((text.size() + 1) * sizeof(wchar_t)));
    RegCloseKey(key);
    return result;
}
#endif
}

QList<RegistryValue> registrationValues(const QString &executable, bool preserveDefault) {
    const QString launch = quoted(executable) + QStringLiteral(" \"%1\"");
    const QString appIcon = quoted(executable) + QStringLiteral(",-101");
    const QString drawing = classes + progId;
    const QString application = classes + QStringLiteral("Applications\\") + QFileInfo(executable).fileName();
    QList<RegistryValue> values{
        {drawing, {}, QStringLiteral("GraphType drawing")},
        {drawing + "\\DefaultIcon", {}, appIcon},
        {drawing + "\\shell", {}, QStringLiteral("open")},
        {drawing + "\\shell\\open\\command", {}, launch},
        {drawing + "\\Application", "ApplicationName", "GraphType"},
        {drawing + "\\Application", "ApplicationDescription", "Scientific drawing editor"},
        {drawing + "\\Application", "ApplicationIcon", appIcon},
        {application, "FriendlyAppName", "GraphType"},
        {application + "\\DefaultIcon", {}, appIcon},
        {application + "\\SupportedTypes", ".gtype", {}},
        {application + "\\shell\\open\\command", {}, launch},
        {classes + ".gtype\\OpenWithProgids", progId, {}, true},
        {capabilities, "ApplicationName", "GraphType"},
        {capabilities, "ApplicationDescription", "Scientific drawing editor"},
        {capabilities, "ApplicationIcon", appIcon},
        {capabilities + "\\FileAssociations", ".gtype", progId},
        {"Software\\RegisteredApplications", "TeXBrains GraphType", capabilities},
    };
    // Set the extension's fallback only for a genuinely unclaimed extension.
    // Existing default applications and the OS-protected UserChoice remain intact.
    if (!preserveDefault)
        values.append({classes + ".gtype", {}, progId});
    return values;
}

bool supported() {
#ifdef Q_OS_WIN
    return true;
#else
    return false;
#endif
}

Result registerCurrentApp() {
#ifdef Q_OS_WIN
    const QFileInfo file(QCoreApplication::applicationFilePath());
    if (!file.isFile() || !file.isAbsolute())
        return {false, false, file.absoluteFilePath()};
    bool preserve = choiceExists() || hasOtherDefault();
    for (const auto &value : registrationValues(file.absoluteFilePath(), preserve)) {
        // Recheck immediately before setting the fallback; a concurrent
        // association change must also be respected.
        if (value.key == classes + ".gtype" && value.name.isEmpty()
            && (choiceExists() || hasOtherDefault())) {
            preserve = true;
            continue;
        }
        const auto status = writeValue(value);
        if (status != ERROR_SUCCESS)
            return {false, preserve, QString::number(status)};
    }
    SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, nullptr, nullptr);
    return {true, preserve, {}};
#else
    return {};
#endif
}
}
