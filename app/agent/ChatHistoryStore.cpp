// SPDX-License-Identifier: MIT
#include "ChatHistoryStore.hpp"

#include <algorithm>
#include <utility>

#include <QCryptographicHash>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLockFile>
#include <QSaveFile>
#include <QStringList>
#include <QUuid>

namespace mitcad::agent {
namespace {

const QString kSuffix = QStringLiteral(".jsonl");
const QString kIndex = QStringLiteral("index.json");
const QString kHistories = QStringLiteral("histories");

bool privateFolder(const QString& directory) {
  if (directory.isEmpty() || !QDir().mkpath(directory)) {
    return false;
  }
  QFile::setPermissions(directory, QFileDevice::ReadOwner | QFileDevice::WriteOwner | QFileDevice::ExeOwner);
  return true;
}

QString cleanAbsolute(const QString& path) {
  return QDir::cleanPath(QFileInfo(path).absoluteFilePath());
}

// The folders that hold removable or network volumes, one per volume: a
// volume that is not there leaves its place in them missing, and that is
// no proof that a file on it is gone.
bool holdsVolumes(const QString& folder) {
  const QString path = QDir::cleanPath(folder);
  static const QStringList containers{QStringLiteral("/media"), QStringLiteral("/mnt"), QStringLiteral("/Volumes"),
                                      QStringLiteral("/net"), QStringLiteral("/Network"), QStringLiteral("/run/media")};
  if (containers.contains(path)) {
    return true;
  }
  // A user's folder of them: /media/<user>, /run/media/<user>.
  const QString parent = QFileInfo(path).path();
  if (parent == QStringLiteral("/media") || parent == QStringLiteral("/run/media")) {
    return true;
  }
  // A network server's folder of shares (//server).
  return path.startsWith(QStringLiteral("//")) && path.count(QLatin1Char('/')) <= 2;
}

} // namespace

ChatHistoryStore::ChatHistoryStore(QString directory) : m_directory(std::move(directory)) {}

QString ChatHistoryStore::keyFor(const QString& designPath) {
  QString path = cleanAbsolute(designPath);
#ifdef Q_OS_WIN
  path = path.toLower();
#endif
  return QString::fromLatin1(QCryptographicHash::hash(path.toUtf8(), QCryptographicHash::Sha256).toHex());
}

QString ChatHistoryStore::fileFor(const QString& designPath) const {
  if (designPath.isEmpty()) {
    return QString();
  }
  return fileForKey(keyFor(designPath));
}

QString ChatHistoryStore::fileForKey(const QString& key) const {
  if (m_directory.isEmpty() || key.isEmpty()) {
    return QString();
  }
  return QDir(m_directory).filePath(key + kSuffix);
}

QByteArray ChatHistoryStore::read(const QString& designPath, qint64 limit) const {
  return designPath.isEmpty() ? QByteArray() : readKey(keyFor(designPath), limit);
}

QByteArray ChatHistoryStore::readKey(const QString& key, qint64 limit) const {
  QFile file(fileForKey(key));
  if (file.fileName().isEmpty() || !file.open(QIODevice::ReadOnly)) {
    return QByteArray();
  }
  const qint64 size = file.size();
  if (size <= limit) {
    return file.readAll();
  }
  // The newest lines: from the first line that starts within the limit.
  file.seek(size - limit);
  QByteArray tail = file.read(limit);
  const qsizetype newline = tail.indexOf('\n');
  return newline < 0 ? QByteArray() : tail.mid(newline + 1);
}

bool ChatHistoryStore::append(const QString& designPath, const QByteArray& lines) const {
  if (designPath.isEmpty()) {
    return false;
  }
  return appendKey(keyFor(designPath), lines);
}

bool ChatHistoryStore::replace(const QString& designPath, const QByteArray& previous, const QByteArray& lines) const {
  const QString path = fileFor(designPath);
  if (path.isEmpty() || !privateFolder(m_directory)) {
    return false;
  }
  QLockFile lock(path + QStringLiteral(".lock"));
  if (!lock.tryLock()) {
    return false;
  }
  QFile source(path);
  if (source.exists()) {
    if (!source.open(QIODevice::ReadOnly) || source.readAll() != previous) {
      return false;
    }
    source.close();
  } else if (!previous.isEmpty()) {
    return false;
  }
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || !file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner) ||
      file.write(lines) != lines.size()) {
    return false;
  }
  return file.commit();
}

bool ChatHistoryStore::appendKey(const QString& key, const QByteArray& lines) const {
  if (lines.isEmpty()) {
    return true;
  }
  if (!privateFolder(m_directory)) {
    return false;
  }
  const QString path = fileForKey(key);
  if (path.isEmpty()) {
    return false;
  }
  QLockFile lock(path + QStringLiteral(".lock"));
  QFile file(path);
  if (!lock.tryLock() || !file.open(QIODevice::WriteOnly | QIODevice::Append)) {
    return false;
  }
  file.setPermissions(QFileDevice::ReadOwner | QFileDevice::WriteOwner);
  return file.write(lines) == lines.size();
}

bool ChatHistoryStore::hasHistory(const QString& designPath) const {
  const QString path = fileFor(designPath);
  return !path.isEmpty() && QFileInfo(path).size() > 0;
}

bool ChatHistoryStore::move(const QString& fromPath, const QString& toPath) const {
  if (fromPath.isEmpty()) {
    return true;
  }
  return moveKey(keyFor(fromPath), toPath);
}

bool ChatHistoryStore::moveKey(const QString& key, const QString& toPath) const {
  const QString from = fileForKey(key);
  const QString toKey = toPath.isEmpty() ? QString() : keyFor(toPath);
  const QString to = fileForKey(toKey);
  if (from.isEmpty() || to.isEmpty() || from == to || !QFileInfo::exists(from)) {
    return true;
  }
  bool moved = false;
  if (!QFileInfo::exists(to)) {
    moved = QFile::rename(from, to);
  } else {
    QFile source(from);
    if (!source.open(QIODevice::ReadOnly)) {
      return false;
    }
    const QByteArray content = source.readAll();
    source.close();
    moved = appendKey(toKey, content) && QFile::remove(from);
  }
  if (moved) {
    moveRecord(key, toKey, cleanAbsolute(toPath));
  }
  return moved;
}

bool ChatHistoryStore::copy(const QString& fromPath, const QString& toPath, const QByteArray& lines) const {
  if (fromPath.isEmpty() || toPath.isEmpty()) {
    return false;
  }
  const QString key = keyFor(fromPath);
  const QString toKey = keyFor(toPath);
  if (key == toKey) {
    return false;
  }
  QFile source(fileForKey(key));
  if (source.fileName().isEmpty() || !source.open(QIODevice::ReadOnly)) {
    return false;
  }
  const QByteArray content = source.readAll();
  source.close();
  if (!appendKey(toKey, content) || !appendKey(toKey, lines)) {
    return false;
  }
  // The copy's record: its own path, the same digest as its original's
  // until it is saved.
  QJsonObject index = readIndex();
  QJsonObject histories = index.value(kHistories).toObject();
  QJsonObject entry = histories.value(key).toObject();
  entry.insert(QStringLiteral("path"), cleanAbsolute(toPath));
  entry.insert(QStringLiteral("time"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
  entry.remove(QStringLiteral("detached"));
  histories.insert(toKey, entry);
  index.insert(kHistories, histories);
  return writeIndex(index);
}

QString ChatHistoryStore::detach(const QString& designPath) const {
  if (designPath.isEmpty()) {
    return QString();
  }
  const QString key = keyFor(designPath);
  const QString from = fileForKey(key);
  if (from.isEmpty() || !QFileInfo::exists(from)) {
    return QString();
  }
  // A key of the same form as a path's, from a value of its own.
  const QString detached = QString::fromLatin1(
      QCryptographicHash::hash(QUuid::createUuid().toByteArray(), QCryptographicHash::Sha256).toHex());
  if (!QFile::rename(from, fileForKey(detached))) {
    return QString();
  }
  QJsonObject index = readIndex();
  QJsonObject histories = index.value(kHistories).toObject();
  QJsonObject entry = histories.take(key).toObject();
  entry.insert(QStringLiteral("path"), cleanAbsolute(designPath));
  entry.insert(QStringLiteral("time"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
  entry.insert(QStringLiteral("detached"), true);
  histories.insert(detached, entry);
  index.insert(kHistories, histories);
  writeIndex(index);
  return detached;
}

bool ChatHistoryStore::clear(const QString& designPath) const {
  const QString path = fileFor(designPath);
  const bool removed = path.isEmpty() || !QFileInfo::exists(path) || QFile::remove(path);
  if (removed && !path.isEmpty()) {
    QJsonObject index = readIndex();
    QJsonObject histories = index.value(kHistories).toObject();
    if (histories.contains(keyFor(designPath))) {
      histories.remove(keyFor(designPath));
      index.insert(kHistories, histories);
      writeIndex(index);
    }
  }
  return removed;
}

bool ChatHistoryStore::clearAll() const {
  if (m_directory.isEmpty()) {
    return true;
  }
  QDir folder(m_directory);
  bool cleared = true;
  const QStringList files = folder.entryList({QStringLiteral("*") + kSuffix}, QDir::Files);
  for (const QString& name : files) {
    cleared = folder.remove(name) && cleared;
  }
  if (folder.exists(kIndex)) {
    cleared = folder.remove(kIndex) && cleared;
  }
  return cleared;
}

bool ChatHistoryStore::record(const QString& designPath, const QString& digest) const {
  if (designPath.isEmpty() || digest.isEmpty() || m_directory.isEmpty()) {
    return false;
  }
  QJsonObject index = readIndex();
  QJsonObject histories = index.value(kHistories).toObject();
  QJsonObject entry;
  entry.insert(QStringLiteral("path"), cleanAbsolute(designPath));
  entry.insert(QStringLiteral("digest"), digest);
  entry.insert(QStringLiteral("time"), QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
  histories.insert(keyFor(designPath), entry);
  index.insert(kHistories, histories);
  return writeIndex(index);
}

QList<ChatHistoryStore::Record> ChatHistoryStore::histories() const {
  QList<Record> records;
  if (m_directory.isEmpty()) {
    return records;
  }
  const QJsonObject index = readIndex().value(kHistories).toObject();
  const QDir folder(m_directory);
  const QFileInfoList files = folder.entryInfoList({QStringLiteral("*") + kSuffix}, QDir::Files);
  for (const QFileInfo& file : files) {
    Record record;
    record.key = file.completeBaseName();
    record.written = file.lastModified();
    const QJsonObject entry = index.value(record.key).toObject();
    record.path = entry.value(QStringLiteral("path")).toString();
    record.digest = entry.value(QStringLiteral("digest")).toString();
    record.time = entry.value(QStringLiteral("time")).toString();
    record.detached = entry.value(QStringLiteral("detached")).toBool();
    records.append(record);
  }
  std::sort(records.begin(), records.end(), [](const Record& a, const Record& b) {
    return a.written != b.written ? a.written > b.written : a.key < b.key;
  });
  return records;
}

QString ChatHistoryStore::designDigest(const QString& designPath) {
  QFile file(designPath);
  if (designPath.isEmpty() || !file.open(QIODevice::ReadOnly)) {
    return QString();
  }
  QCryptographicHash hash(QCryptographicHash::Sha256);
  if (!hash.addData(&file)) {
    return QString();
  }
  return QString::fromLatin1(hash.result().toHex());
}

QString ChatHistoryStore::placeState(const QString& recordedPath, const QString& digest, const QString& openPath) {
  if (recordedPath.isEmpty()) {
    return QStringLiteral("unreachable");
  }
  const QFileInfo recorded(recordedPath);
  if (recorded.exists()) {
    const QString there = recorded.canonicalFilePath();
    if (!there.isEmpty() && there == QFileInfo(openPath).canonicalFilePath()) {
      return QStringLiteral("alias");
    }
    if (!recorded.isFile()) {
      return QStringLiteral("changed");
    }
    const QString held = designDigest(recordedPath);
    if (held.isEmpty()) {
      return QStringLiteral("unreachable");
    }
    return held == digest ? QStringLiteral("same") : QStringLiteral("changed");
  }
  return reachableFolder(recorded.absolutePath()) ? QStringLiteral("gone") : QStringLiteral("unreachable");
}

bool ChatHistoryStore::reachableFolder(const QString& folder) {
  if (folder.isEmpty()) {
    return false;
  }
  QString current = cleanAbsolute(folder);
  const QFileInfo own(current);
  if (own.isDir()) {
    // The file's own folder: that the file is not in it is seen.
    return own.isReadable();
  }
  // A folder above it moved or renamed (a project folder), or a volume
  // that is not there: the nearest folder above that is there tells.
  for (;;) {
    const QString parent = QFileInfo(current).path();
    if (parent.isEmpty() || parent == current) {
      return false;
    }
    current = parent;
    const QFileInfo up(current);
    if (!up.exists()) {
      continue;
    }
    if (!up.isDir() || !up.isReadable() || QDir(current).isRoot() || holdsVolumes(current)) {
      return false;
    }
    return !QDir(current).isEmpty(QDir::AllEntries | QDir::NoDotAndDotDot | QDir::Hidden | QDir::System);
  }
}

ChatHistoryStore::Found ChatHistoryStore::find(const QString& designPath, const QString& digest,
                                               const std::function<QJsonObject(const QJsonArray&)>& decide,
                                               const QByteArray& copyLines) const {
  Found found;
  if (designPath.isEmpty() || digest.isEmpty() || !decide || hasHistory(designPath)) {
    return found;
  }
  const QString own = keyFor(designPath);
  QJsonArray candidates;
  QHash<QString, QString> paths;
  for (const Record& record : histories()) {
    if (record.key == own || record.detached || record.path.isEmpty() || record.digest != digest) {
      continue;
    }
    QJsonObject candidate;
    candidate.insert(QStringLiteral("key"), record.key);
    candidate.insert(QStringLiteral("state"), placeState(record.path, digest, designPath));
    candidate.insert(QStringLiteral("time"), record.time);
    candidates.append(candidate);
    paths.insert(record.key, record.path);
  }
  if (candidates.isEmpty()) {
    return found;
  }
  const QJsonObject answer = decide(candidates);
  const QString action = answer.value(QStringLiteral("action")).toString();
  const QString key = answer.value(QStringLiteral("key")).toString();
  if (action == QStringLiteral("move") && paths.contains(key)) {
    if (moveKey(key, designPath)) {
      found.action = Found::Action::Moved;
      found.key = key;
      found.formerPath = paths.value(key);
    }
  } else if (action == QStringLiteral("copy") && paths.contains(key)) {
    if (copy(paths.value(key), designPath, copyLines)) {
      found.action = Found::Action::Copied;
      found.key = key;
      found.formerPath = paths.value(key);
    }
  } else if (action == QStringLiteral("ask")) {
    found.action = Found::Action::Ask;
    for (const QJsonValue& value : answer.value(QStringLiteral("keys")).toArray()) {
      found.keys << value.toString();
    }
  }
  return found;
}

QJsonObject ChatHistoryStore::readIndex() const {
  QFile file(m_directory.isEmpty() ? QString() : QDir(m_directory).filePath(kIndex));
  if (file.fileName().isEmpty() || !file.open(QIODevice::ReadOnly)) {
    return QJsonObject();
  }
  return QJsonDocument::fromJson(file.readAll()).object();
}

bool ChatHistoryStore::writeIndex(const QJsonObject& index) const {
  if (!privateFolder(m_directory)) {
    return false;
  }
  QJsonObject written = index;
  written.insert(QStringLiteral("v"), 1);
  const QString path = QDir(m_directory).filePath(kIndex);
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly)) {
    return false;
  }
  file.write(QJsonDocument(written).toJson(QJsonDocument::Indented));
  if (!file.commit()) {
    return false;
  }
  QFile::setPermissions(path, QFileDevice::ReadOwner | QFileDevice::WriteOwner);
  return true;
}

bool ChatHistoryStore::moveRecord(const QString& key, const QString& toKey, const QString& toPath) const {
  QJsonObject index = readIndex();
  QJsonObject histories = index.value(kHistories).toObject();
  if (!histories.contains(key)) {
    return true;
  }
  QJsonObject entry = histories.take(key).toObject();
  if (!toPath.isEmpty() && !toKey.isEmpty()) {
    entry.insert(QStringLiteral("path"), toPath);
    entry.remove(QStringLiteral("detached"));
    histories.insert(toKey, entry);
  }
  index.insert(kHistories, histories);
  return writeIndex(index);
}

} // namespace mitcad::agent
