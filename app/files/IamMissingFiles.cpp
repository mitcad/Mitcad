// SPDX-License-Identifier: MIT
#include "IamMissingFiles.hpp"

#include <QDir>
#include <QDirIterator>
#include <QFileInfo>
#include <QJsonArray>
#include <QRegularExpression>
#include <QSet>

namespace mitcad {
namespace {

const QString kSearchFolders = QStringLiteral("import/iamSearchFolders");

QString cleanFolder(const QString& folder) { return QDir::cleanPath(QDir::fromNativeSeparators(folder.trimmed())); }

} // namespace

QVector<IamMissingFile> iamMissingFiles(const QJsonObject& listing) {
  QVector<IamMissingFile> out;
  for (const QJsonValue& value : listing.value(QStringLiteral("files")).toArray()) {
    const QJsonObject file = value.toObject();
    if (file.value(QStringLiteral("found_by")).toString() != QLatin1String("missing")) {
      continue;
    }
    IamMissingFile missing;
    missing.saved = file.value(QStringLiteral("saved")).toString();
    missing.name = file.value(QStringLiteral("name")).toString();
    if (missing.name.isEmpty()) {
      // A saved path's separators are its system's, whatever this one's.
      missing.name = missing.saved.section(QRegularExpression(QStringLiteral("[\\\\/]")), -1);
    }
    missing.assembly = file.value(QStringLiteral("kind")).toString() == QLatin1String("assembly");
    for (const QJsonValue& occurrence : file.value(QStringLiteral("occurrences")).toArray()) {
      missing.occurrences << occurrence.toString();
    }
    out.append(missing);
  }
  return out;
}

QStringList missingFilePaths(const QJsonObject& result, const QString& folder) {
  // Absolute on the system that saved it, whatever this one is: a drive, a
  // share or a root.
  static const QRegularExpression absolute(QStringLiteral("^(?:[A-Za-z]:[\\\\/]|[\\\\/])"));
  QStringList paths;
  for (const IamMissingFile& file : iamMissingFiles(result)) {
    if (file.saved.isEmpty()) {
      continue;
    }
    QString path = file.saved;
    if (!absolute.match(path).hasMatch()) {
      path = QDir::cleanPath(QDir(folder).absoluteFilePath(path.replace(QLatin1Char('\\'), QLatin1Char('/'))));
    }
    if (!paths.contains(path)) {
      paths << path;
    }
  }
  return paths;
}

QStringList iamSearchFolders(const QSettings& settings) {
  QStringList folders;
  for (const QString& folder : settings.value(kSearchFolders).toStringList()) {
    const QString clean = cleanFolder(folder);
    if (!folder.trimmed().isEmpty() && !folders.contains(clean) && folders.size() < kMaxIamSearchFolders) {
      folders << clean;
    }
  }
  return folders;
}

void saveIamSearchFolders(QSettings& settings, const QStringList& folders) {
  QStringList clean;
  for (const QString& folder : folders) {
    const QString each = cleanFolder(folder);
    if (!folder.trimmed().isEmpty() && !clean.contains(each) && clean.size() < kMaxIamSearchFolders) {
      clean << each;
    }
  }
  if (clean.isEmpty()) {
    settings.remove(kSearchFolders);
  } else {
    settings.setValue(kSearchFolders, clean);
  }
}

void rememberIamSearchFolder(QSettings& settings, const QString& folder) {
  if (folder.trimmed().isEmpty()) {
    return;
  }
  QStringList folders = iamSearchFolders(settings);
  folders.removeAll(cleanFolder(folder));
  folders.prepend(cleanFolder(folder));
  saveIamSearchFolders(settings, folders);
}

QHash<QString, QStringList> filesByName(const QString& folder, const QStringList& names) {
  QSet<QString> wanted;
  for (const QString& name : names) {
    wanted.insert(name.toLower());
  }
  QHash<QString, QStringList> found;
  if (wanted.isEmpty() || folder.isEmpty()) {
    return found;
  }
  int entries = 0;
  const QDir base(folder);
  QDirIterator it(folder, QDir::Files, QDirIterator::Subdirectories);
  while (it.hasNext() && entries < kMaxSearchedEntries) {
    ++entries;
    const QString path = QDir::cleanPath(it.next());
    const QString name = it.fileName().toLower();
    if (!wanted.contains(name)) {
      continue;
    }
    // Names starting with a dot are hidden on every system, as the
    // import's own search takes them (on Windows the system lists them).
    const QString relative = base.relativeFilePath(path);
    if (relative.startsWith(QLatin1Char('.')) || relative.contains(QStringLiteral("/."))) {
      continue;
    }
    found[name] << path;
  }
  // Whatever order the system lists them in.
  for (QStringList& paths : found) {
    paths.sort();
  }
  return found;
}

QHash<QString, QString> findFilesByName(const QString& folder, const QStringList& names) {
  const QHash<QString, QStringList> all = filesByName(folder, names);
  QHash<QString, QString> found;
  for (auto it = all.constBegin(); it != all.constEnd(); ++it) {
    found.insert(it.key(), it.value().first());
  }
  return found;
}

} // namespace mitcad
