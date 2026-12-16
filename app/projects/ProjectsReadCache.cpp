// SPDX-License-Identifier: MIT
#include "ProjectsReadCache.hpp"

#include <algorithm>
#include <utility>

#include <QDir>
#include <QHash>
#include <QJsonArray>
#include <QJsonValue>
#include <QMutex>
#include <QMutexLocker>
#include <QVector>

namespace mitcad {
namespace {

QString clean(const QString& path) { return QDir::cleanPath(QDir::fromNativeSeparators(path)); }

// A folder's key: its clean path, without case on Windows (as sameRoot).
QString keyOf(const QString& path) {
#ifdef _WIN32
  return clean(path).toLower();
#else
  return clean(path);
#endif
}

// The folder a project's folder is in ("" none).
QString parentOf(const QString& root) {
  const QString path = clean(root);
  const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
  return slash <= 0 ? QString() : path.left(slash);
}

struct Remembered {
  QString root; // as the read gave it
  QJsonObject entry;
};

QMutex& mutex() {
  static QMutex shared;
  return shared;
}

QHash<QString, Remembered>& remembered() {
  static QHash<QString, Remembered> entries;
  return entries;
}

} // namespace

void rememberProjectsRead(const QJsonObject& answer) {
  if (answer.contains(QStringLiteral("error"))) {
    return;
  }
  const QJsonArray projects = answer.value(QStringLiteral("projects")).toArray();
  const QMutexLocker lock(&mutex());
  for (const QJsonValue& value : projects) {
    const QJsonObject entry = value.toObject();
    const QString root = clean(entry.value(QStringLiteral("root")).toString());
    if (!root.isEmpty()) {
      remembered().insert(keyOf(root), Remembered{root, entry});
    }
  }
}

QJsonObject projectsReadBefore(const QStringList& known, const QString& projectsFolder, const QStringList& hidden) {
  QJsonArray projects;
  QStringList listed;
  const auto take = [&projects](QJsonObject entry, bool isKnown) {
    entry.insert(QStringLiteral("known"), isKnown);
    projects.append(entry);
  };
  const QMutexLocker lock(&mutex());
  for (const QString& given : known) {
    const QString key = keyOf(given);
    if (clean(given).isEmpty() || listed.contains(key)) {
      continue;
    }
    listed << key;
    const auto found = remembered().constFind(key);
    if (found != remembered().constEnd()) {
      take(found->entry, true);
    }
  }
  if (!projectsFolder.isEmpty()) {
    const QString folder = keyOf(projectsFolder);
    QStringList hiddenKeys;
    for (const QString& root : hidden) {
      hiddenKeys << keyOf(root);
    }
    QVector<const Remembered*> inFolder;
    for (auto it = remembered().constBegin(); it != remembered().constEnd(); ++it) {
      if (keyOf(parentOf(it->root)) == folder && !listed.contains(it.key()) && !hiddenKeys.contains(it.key())) {
        inFolder << &it.value();
      }
    }
    // By the folder's name, as the projects folder is read.
    std::sort(inFolder.begin(), inFolder.end(), [](const Remembered* a, const Remembered* b) {
      const QString aName = a->root.section(QLatin1Char('/'), -1);
      const QString bName = b->root.section(QLatin1Char('/'), -1);
      const int order = aName.compare(bName, Qt::CaseInsensitive);
      return order != 0 ? order < 0 : aName < bName;
    });
    for (const Remembered* entry : std::as_const(inFolder)) {
      take(entry->entry, false);
    }
  }
  return {{QStringLiteral("projects"), projects}};
}

void forgetProjectsRead() {
  const QMutexLocker lock(&mutex());
  remembered().clear();
}

} // namespace mitcad
