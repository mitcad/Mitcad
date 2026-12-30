// SPDX-License-Identifier: MIT
#include "MissingLinks.hpp"

#include <QDir>
#include <QFileInfo>
#include <QJsonArray>

#include "IamMissingFiles.hpp"

namespace mitcad {
namespace {

// How many names two paths share from their ends upwards.
int sharedEnd(const QString& a, const QString& b) {
  const QStringList first = a.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  const QStringList second = b.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  int shared = 0;
  while (shared < first.size() && shared < second.size() &&
         first.at(first.size() - 1 - shared).compare(second.at(second.size() - 1 - shared), Qt::CaseInsensitive) == 0) {
    ++shared;
  }
  return shared;
}

} // namespace

QVector<MissingLink> missingLinks(const QJsonObject& answer) {
  QVector<MissingLink> out;
  for (const QJsonValue& value : answer.value(QStringLiteral("links")).toArray()) {
    const QJsonObject entry = value.toObject();
    MissingLink link;
    link.component = entry.value(QStringLiteral("component")).toString();
    link.name = entry.value(QStringLiteral("name")).toString();
    link.path = entry.value(QStringLiteral("path")).toString();
    link.file = QDir::cleanPath(QDir::fromNativeSeparators(entry.value(QStringLiteral("file")).toString()));
    for (const QJsonValue& file : entry.value(QStringLiteral("used_by")).toArray()) {
      link.usedBy << QDir::cleanPath(QDir::fromNativeSeparators(file.toString()));
    }
    out.append(link);
  }
  return out;
}

QString nearestFolder(const QString& file) {
  QString folder = QFileInfo(file).absolutePath();
  while (!QFileInfo(folder).isDir()) {
    const QString above = QFileInfo(folder).absolutePath();
    if (above == folder) {
      return QString();
    }
    folder = above;
  }
  return folder;
}

QString sameEndingPatterns(const QString& name) {
  const QString suffix = QFileInfo(name).suffix().toLower();
  return suffix.isEmpty() ? QStringLiteral("*") : QStringLiteral("*.%1 *.%2").arg(suffix, suffix.toUpper());
}

QHash<QString, QString> findMovedFiles(const QString& folder, const QStringList& missing) {
  QStringList names;
  for (const QString& file : missing) {
    names << QFileInfo(file).fileName();
  }
  const QHash<QString, QStringList> named = filesByName(folder, names);
  QHash<QString, QString> found;
  for (const QString& file : missing) {
    int best = 0;
    for (const QString& candidate : named.value(QFileInfo(file).fileName().toLower())) {
      if (const int shared = sharedEnd(file, candidate); shared > best) {
        best = shared;
        found.insert(file, candidate);
      }
    }
  }
  return found;
}

} // namespace mitcad
