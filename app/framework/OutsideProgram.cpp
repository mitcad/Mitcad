// SPDX-License-Identifier: MIT
// Outside programs started with the user's environment (mitcad#4099): see
// OutsideProgram.hpp.
#include "framework/OutsideProgram.hpp"

#include <QProcess>
#include <QtGlobal>

#include <algorithm>

namespace mitcad {

namespace {

QByteArray recordName(const char* name) { return QByteArray(kUserVariablePrefix) + name; }

bool isRecord(const QString& key) {
  const QString prefix = QString::fromLatin1(kUserVariablePrefix);
  return key.size() > prefix.size() && key.startsWith(prefix, Qt::CaseInsensitive);
}

} // namespace

void keepUserValue(const char* name) {
  const QByteArray record = recordName(name);
  if (qEnvironmentVariableIsSet(record.constData())) {
    return;
  }
  const QByteArray value = qgetenv(name);
  qputenv(record.constData(), value.isEmpty() ? QByteArray(kUserVariableNone) : value);
}

void setOwnVariable(const char* name, const QByteArray& value) {
  keepUserValue(name);
  qputenv(name, value);
}

void unsetOwnVariable(const char* name) {
  keepUserValue(name);
  qunsetenv(name);
}

QProcessEnvironment userEnvironment(const QProcessEnvironment& own) {
  QProcessEnvironment user = own;
  const int prefix = static_cast<int>(qstrlen(kUserVariablePrefix));
  for (const QString& key : own.keys()) {
    if (!isRecord(key)) {
      continue;
    }
    user.remove(key);
    const QString name = key.mid(prefix);
    const QString value = own.value(key);
    if (value == QLatin1String(kUserVariableNone)) {
      user.remove(name);
    } else {
      user.insert(name, value);
    }
  }
  return user;
}

QProcessEnvironment userEnvironment() { return userEnvironment(QProcessEnvironment::systemEnvironment()); }

QString environmentDifferences(const QProcessEnvironment& own, const QProcessEnvironment& given) {
  QStringList names = own.keys();
  for (const QString& key : given.keys()) {
    if (!own.contains(key)) {
      names << key;
    }
  }
  std::sort(names.begin(), names.end());
  QStringList differences;
  for (const QString& name : names) {
    if (isRecord(name)) {
      continue; // MitCad's bookkeeping, not a variable a program reads
    }
    const bool mine = own.contains(name);
    const bool theirs = given.contains(name);
    const QString value = given.value(name);
    if (mine && !theirs) {
      differences << (name.startsWith(QLatin1String("MITCAD_"), Qt::CaseInsensitive)
                          ? QStringLiteral("without %1").arg(name)
                          : QStringLiteral("without %1=%2").arg(name, own.value(name)));
    } else if (!mine && theirs) {
      differences << QStringLiteral("%1=%2").arg(name, value);
    } else if (own.value(name) != value) {
      differences << QStringLiteral("%1=%2 (MitCad's %3)").arg(name, value, own.value(name));
    }
  }
  return differences.isEmpty() ? QStringLiteral("as MitCad's") : differences.join(QStringLiteral(", "));
}

bool startOutsideProgram(QProcess& process, qint64* pid, QString* differences) {
  const QProcessEnvironment own = QProcessEnvironment::systemEnvironment();
  const QProcessEnvironment user = userEnvironment(own);
  if (differences) {
    *differences = environmentDifferences(own, user);
  }
  process.setProcessEnvironment(user);
  return process.startDetached(pid);
}

bool startOutsideProgram(const QString& program, const QStringList& arguments, const QString& folder, qint64* pid,
                         QString* differences) {
  QProcess process;
  process.setProgram(program);
  process.setArguments(arguments);
  if (!folder.isEmpty()) {
    process.setWorkingDirectory(folder);
  }
  return startOutsideProgram(process, pid, differences);
}

} // namespace mitcad
