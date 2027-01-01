// SPDX-License-Identifier: MIT
#include "NewDesignName.hpp"

#include <algorithm>
#include <array>
#include <utility>

#include <QDir>
#include <QFileInfo>
#include <QObject>
#include <QStringList>
#include <QTemporaryFile>

namespace mitcad {
namespace {

const QString kSuffix = QStringLiteral(".mitcad");
// Room for _2, .mitcad and a recovery copy's or lock's own ending in the 255
// bytes a file's name may have.
constexpr qsizetype kMostBytes = 200;

QString expanded(const QString& pattern, const QDateTime& when) {
  static const std::array<std::pair<const char*, const char*>, 7> tokens{{
      {"{YYYY}", "yyyy"},
      {"{YY}", "yy"},
      {"{MM}", "MM"},
      {"{DD}", "dd"},
      {"{HH}", "HH"},
      {"{mm}", "mm"},
      {"{ss}", "ss"},
  }};
  QString name = pattern;
  for (const auto& [token, format] : tokens) {
    name.replace(QLatin1String(token), when.toString(QLatin1String(format)));
  }
  name = name.trimmed();
  if (name.endsWith(kSuffix, Qt::CaseInsensitive)) {
    name = name.chopped(kSuffix.size()).trimmed();
  }
  return name;
}

// A name that Windows keeps for a device, also with an extension.
bool deviceName(const QString& name) {
  const QString stem = name.section(QLatin1Char('.'), 0, 0).trimmed().toUpper();
  static const QStringList devices{QStringLiteral("CON"), QStringLiteral("PRN"), QStringLiteral("AUX"),
                                   QStringLiteral("NUL")};
  if (devices.contains(stem)) {
    return true;
  }
  return stem.size() == 4 && (stem.startsWith(QLatin1String("COM")) || stem.startsWith(QLatin1String("LPT"))) &&
         stem.at(3) >= QLatin1Char('1') && stem.at(3) <= QLatin1Char('9');
}

QString nameProblem(const QString& name) {
  if (!std::all_of(name.cbegin(), name.cend(), fileNameCanHold)) {
    return fileNameCharactersProblem();
  }
  if (name.isEmpty() || deviceName(name)) {
    return QObject::tr("A file cannot have this name.");
  }
  if (name.startsWith(QLatin1Char('.'))) {
    return QObject::tr("The name cannot start with a dot: the file would be hidden.");
  }
  if (name.toUtf8().size() > kMostBytes) {
    return QObject::tr("The name is too long.");
  }
  return {};
}

} // namespace

bool fileNameCanHold(QChar character) {
  return character.unicode() >= 0x20 && character.unicode() != 0x7f &&
         !QStringLiteral("\\/:*?\"<>|").contains(character);
}

QString fileNameCharactersProblem() {
  return QObject::tr("A file name cannot have any of these characters: \\ / : * ? \" < > |");
}

QString newDesignPatternProblem(const QString& pattern) {
  if (pattern.trimmed().isEmpty()) {
    return {};
  }
  // Every time gives as many digits, so any time tells.
  return nameProblem(expanded(pattern, QDateTime(QDate(2000, 1, 1), QTime(0, 0))));
}

QString newDesignNameFrom(const QString& pattern, const QDateTime& when) {
  if (pattern.trimmed().isEmpty()) {
    return {};
  }
  const QString name = expanded(pattern, when);
  return nameProblem(name).isEmpty() ? name : QString();
}

QDateTime newDesignTime() {
  const QDateTime given =
      QDateTime::fromString(qEnvironmentVariable("MITCAD_TEST_NEW_DESIGN_TIME"), Qt::ISODate);
  return given.isValid() ? given : QDateTime::currentDateTime();
}

QSet<QString> namesTakenIn(const QString& folder) {
  QSet<QString> taken;
  if (folder.isEmpty()) {
    return taken;
  }
  const QStringList entries =
      QDir(folder).entryList(QDir::AllEntries | QDir::Hidden | QDir::System | QDir::NoDotAndDotDot);
  for (const QString& entry : entries) {
    taken.insert(entry.toLower());
  }
  return taken;
}

QString freeDesignName(const QString& base, const QSet<QString>& taken) {
  QString name = base;
  for (int n = 2;; ++n) {
    const QString lower = name.toLower();
    if (!taken.contains(lower) && !taken.contains(lower + kSuffix)) {
      return name;
    }
    name = QStringLiteral("%1_%2").arg(base, QString::number(n));
  }
}

QString newDesignFolderProblem(const QString& folder) {
  if (folder.trimmed().isEmpty()) {
    return QObject::tr("No folder is chosen for new designs. Choose one in Preferences › Files and Saving.");
  }
  const QString shown = QDir::toNativeSeparators(folder);
  if (!QDir::isAbsolutePath(folder) || !QFileInfo(folder).isDir()) {
    return QObject::tr("The folder for new designs, %1, does not exist.").arg(shown);
  }
  QTemporaryFile probe(QDir(folder).filePath(QStringLiteral(".mitcad-XXXXXX")));
  if (!probe.open()) {
    return QObject::tr("MitCad cannot write in the folder for new designs, %1.").arg(shown);
  }
  return {};
}

} // namespace mitcad
