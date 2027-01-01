#pragma once

#include <QString>
#include <QList>
#include <QByteArray>

namespace FileAssociation {
struct Result {
    bool ok = false;
    bool existingDefault = false;
    QString detail;
};

struct RegistryValue {
    QString key;
    QString name;
    QString value;
    bool none = false; // OpenWithProgids requires an empty REG_NONE.
};

// All keys are relative to HKCU; no UserChoice key is ever written.
QList<RegistryValue> registrationValues(const QString &executable, bool preserveDefault);
bool supported();
Result registerCurrentApp();
}
