// SPDX-License-Identifier: MIT
#include "ProjectsReadCache.hpp"

#include <algorithm>
#include <iterator>
#include <utility>

#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QHash>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QMutex>
#include <QMutexLocker>
#include <QSaveFile>
#include <QStandardPaths>
#include <QVector>
#include <QtLogging>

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

struct RememberedPreset {
  qint64 size = -1;
  QDateTime modified;
  FilePreset preset;
};

struct Memory {
  QHash<QString, Remembered> projects;       // by keyOf(root)
  QHash<QString, RememberedPreset> presets;  // by the file's path
  bool loaded = false;                       // the file of earlier runs was looked at
  QByteArray onDisk;                         // what it holds
};

QMutex& mutex() {
  static QMutex shared;
  return shared;
}

// The file's format; another one is not used.
constexpr int kFormat = 1;
// A larger file is not one that MitCad wrote.
constexpr qint64 kMaxFileBytes = 256LL * 1024 * 1024;

QString rowsFile() {
  const QString folder = projectReadsFolder();
  return folder.isEmpty() ? QString() : QDir(folder).filePath(QStringLiteral("rows.json"));
}

// What earlier runs kept.
void load(Memory* memory) {
  QFile file(rowsFile());
  if (file.fileName().isEmpty() || file.size() > kMaxFileBytes || !file.open(QIODevice::ReadOnly)) {
    return;
  }
  const QByteArray data = file.readAll();
  const QJsonObject kept = QJsonDocument::fromJson(data).object();
  if (kept.value(QStringLiteral("format")).toInt() != kFormat) {
    return;
  }
  memory->onDisk = data;
  for (const QJsonValue& value : kept.value(QStringLiteral("projects")).toArray()) {
    const QJsonObject entry = value.toObject();
    const QString root = clean(entry.value(QStringLiteral("root")).toString());
    if (!root.isEmpty()) {
      memory->projects.insert(keyOf(root), Remembered{root, entry});
    }
  }
  // Another version may tell a preset otherwise.
  if (kept.value(QStringLiteral("app")).toString() != QCoreApplication::applicationVersion()) {
    return;
  }
  for (const QJsonValue& value : kept.value(QStringLiteral("presets")).toArray()) {
    const QJsonArray preset = value.toArray();
    memory->presets.insert(preset.at(0).toString(),
                           RememberedPreset{preset.at(1).toInteger(-1),
                                            QDateTime::fromMSecsSinceEpoch(preset.at(2).toInteger()),
                                            FilePreset{preset.at(3).toString(), true}});
  }
}

// With mutex() held.
Memory& memory() {
  static Memory shared;
  if (!shared.loaded) {
    shared.loaded = true;
    load(&shared);
  }
  return shared;
}

QHash<QString, Remembered>& remembered() { return memory().projects; }

// The file's contents: the projects in their keys' order, without how long
// their reads took and without the edit locks, and their designs' presets.
QByteArray fileContents(const QHash<QString, Remembered>& projects, const QHash<QString, RememberedPreset>& presets) {
  QStringList keys = projects.keys();
  keys.sort();
  QJsonArray entries;
  QJsonArray keptPresets;
  for (const QString& key : std::as_const(keys)) {
    const Remembered project = projects.value(key);
    QJsonObject entry = project.entry;
    entry.remove(QStringLiteral("read_ms"));
    if (entry.contains(QStringLiteral("tree"))) {
      QJsonObject tree = entry.value(QStringLiteral("tree")).toObject();
      tree.remove(QStringLiteral("read"));
      QJsonArray designs = tree.value(QStringLiteral("designs")).toArray();
      for (qsizetype i = 0; i < designs.size(); ++i) {
        QJsonObject design = designs.at(i).toObject();
        const QString path = QDir(project.root).filePath(design.value(QStringLiteral("path")).toString());
        const auto preset = presets.constFind(path);
        // One that could not be read may be readable the next time.
        if (preset != presets.constEnd() && preset->preset.read) {
          keptPresets.append(QJsonArray{path, preset->size, preset->modified.toMSecsSinceEpoch(), preset->preset.id});
        }
        if (design.contains(QStringLiteral("lock"))) {
          design.insert(QStringLiteral("lock"), QJsonValue::Null);
          designs.replace(i, design);
        }
      }
      tree.insert(QStringLiteral("designs"), designs);
      entry.insert(QStringLiteral("tree"), tree);
    }
    entries.append(entry);
  }
  return QJsonDocument(QJsonObject{{QStringLiteral("format"), kFormat},
                                   {QStringLiteral("app"), QCoreApplication::applicationVersion()},
                                   {QStringLiteral("projects"), entries},
                                   {QStringLiteral("presets"), keptPresets}})
      .toJson(QJsonDocument::Compact);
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

void keepOnlyProjectsRead(const QJsonObject& answer) {
  QStringList keys;
  for (const QJsonValue& value : answer.value(QStringLiteral("projects")).toArray()) {
    keys << keyOf(value.toObject().value(QStringLiteral("root")).toString());
  }
  const QMutexLocker lock(&mutex());
  QHash<QString, Remembered>& projects = remembered();
  for (auto it = projects.begin(); it != projects.end();) {
    it = keys.contains(it.key()) ? std::next(it) : projects.erase(it);
  }
}

bool presetReadBefore(const QString& path, qint64 size, const QDateTime& modified, FilePreset* preset) {
  const QMutexLocker lock(&mutex());
  const QHash<QString, RememberedPreset>& presets = memory().presets;
  const auto found = presets.constFind(path);
  if (found == presets.constEnd() || found->size != size || found->modified != modified) {
    return false;
  }
  *preset = found->preset;
  return true;
}

void rememberPreset(const QString& path, qint64 size, const QDateTime& modified, const FilePreset& preset) {
  const QMutexLocker lock(&mutex());
  memory().presets.insert(path, RememberedPreset{size, modified, preset});
}

QString projectReadsFolder() {
  const QString given = qEnvironmentVariable("MITCAD_PROJECT_READS");
  if (given == QLatin1String("off")) {
    return QString();
  }
  if (!given.isEmpty()) {
    return QDir::cleanPath(QDir(given).absolutePath());
  }
  const QString settings = qEnvironmentVariable("MITCAD_SETTINGS_DIR");
  const QString place = settings.isEmpty() ? QStandardPaths::writableLocation(QStandardPaths::CacheLocation)
                                           : QDir(settings).absolutePath();
  // Never relative to the working directory, which may be a project's.
  return place.isEmpty() ? QString() : QDir(place).filePath(QStringLiteral("project-reads"));
}

void saveProjectsRead() {
  // One at a time, so that the newest contents are written last.
  static QMutex saving;
  const QMutexLocker one(&saving);
  const QString path = rowsFile();
  if (path.isEmpty()) {
    return;
  }
  QHash<QString, Remembered> projects;
  QHash<QString, RememberedPreset> presets;
  QByteArray onDisk;
  {
    const QMutexLocker lock(&mutex());
    const Memory& shared = memory();
    projects = shared.projects;
    presets = shared.presets;
    onDisk = shared.onDisk;
  }
  // Not while the lock is held: the window waits for it as a page shows.
  const QByteArray contents = fileContents(projects, presets);
  if (contents == onDisk) {
    return;
  }
  const QString folder = projectReadsFolder();
  if (!QDir().mkpath(folder)) {
    qWarning().noquote() << QStringLiteral("The projects read are not kept for the next start: %1 cannot be made").arg(folder);
    return;
  }
  // The projects' and designs' names are the user's alone.
  QFile::setPermissions(folder, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(contents) != contents.size() || !file.commit()) {
    qWarning().noquote() << QStringLiteral("The projects read are not kept for the next start: %1").arg(file.errorString());
    return;
  }
  const QMutexLocker lock(&mutex());
  memory().onDisk = contents;
}

void forgetProjectsRead(bool reload) {
  const QMutexLocker lock(&mutex());
  Memory& shared = memory();
  shared = Memory();
  shared.loaded = !reload;
}

} // namespace mitcad
