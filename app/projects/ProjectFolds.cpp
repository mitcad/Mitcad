// SPDX-License-Identifier: MIT
#include "ProjectFolds.hpp"

#include <algorithm>
#include <utility>

#include <QDir>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QSettings>

namespace mitcad {

QString ProjectFolds::settingKey() { return QStringLiteral("projects/foldedFolders"); }

ProjectFolds ProjectFolds::load() {
  const QSettings settings;
  return load(settings);
}

ProjectFolds ProjectFolds::load(const QSettings& settings) {
  return fromText(settings.value(settingKey()).toString());
}

void ProjectFolds::save() const {
  QSettings settings;
  save(settings);
}

void ProjectFolds::save(QSettings& settings) const {
  if (m_folded.isEmpty()) {
    settings.remove(settingKey());
  } else {
    settings.setValue(settingKey(), toText());
  }
}

QString ProjectFolds::projectKey(const QString& root) {
  const QString key = QDir::cleanPath(QDir::fromNativeSeparators(root));
#ifdef _WIN32
  return key.toLower();
#else
  return key;
#endif
}

QString ProjectFolds::folderKey(const QString& folder) {
  QString key = QDir::fromNativeSeparators(folder);
  while (key.startsWith(QLatin1Char('/'))) {
    key.remove(0, 1);
  }
  while (key.endsWith(QLatin1Char('/'))) {
    key.chop(1);
  }
  return key;
}

bool ProjectFolds::inBranch(const QString& path, const QString& folder) {
  const QString inner = folderKey(path);
  const QString outer = folderKey(folder);
  if (outer.isEmpty()) {
    return true;
  }
  return inner == outer || inner.startsWith(outer + QLatin1Char('/'));
}

bool ProjectFolds::isFolded(const QString& root, const QString& folder) const {
  const auto it = m_folded.constFind(projectKey(root));
  return it != m_folded.cend() && it->contains(folderKey(folder));
}

bool ProjectFolds::setFolded(const QString& root, const QString& folder, bool folded) {
  const QString path = folderKey(folder);
  if (root.isEmpty() || path.isEmpty()) {
    return false;
  }
  const QString key = projectKey(root);
  if (folded) {
    QSet<QString>& set = m_folded[key];
    if (set.contains(path)) {
      return false;
    }
    set.insert(path);
    return true;
  }
  auto it = m_folded.find(key);
  if (it == m_folded.end() || !it->remove(path)) {
    return false;
  }
  if (it->isEmpty()) {
    m_folded.erase(it);
  }
  return true;
}

bool ProjectFolds::foldBranch(const QString& root, const QString& folder, const QStringList& folders) {
  bool changed = false;
  if (!folderKey(folder).isEmpty()) {
    changed = setFolded(root, folder, true);
  }
  for (const QString& each : folders) {
    if (inBranch(each, folder)) {
      changed = setFolded(root, each, true) || changed;
    }
  }
  return changed;
}

bool ProjectFolds::moveBranch(const QString& root, const QString& from, const QString& to) {
  const QString was = folderKey(from);
  const QString now = folderKey(to);
  const auto it = m_folded.find(projectKey(root));
  if (it == m_folded.end() || was.isEmpty() || now.isEmpty() || was == now) {
    return false;
  }
  bool changed = false;
  QSet<QString> moved;
  for (const QString& folder : std::as_const(*it)) {
    if (inBranch(folder, was)) {
      moved.insert(now + folder.mid(was.size()));
      changed = true;
    } else {
      moved.insert(folder);
    }
  }
  *it = moved;
  return changed;
}

bool ProjectFolds::keepOnly(const QString& root, const QStringList& folders) {
  auto it = m_folded.find(projectKey(root));
  if (it == m_folded.end()) {
    return false;
  }
  QSet<QString> there;
  for (const QString& folder : folders) {
    there.insert(folderKey(folder));
  }
  bool changed = false;
  for (auto folded = it->begin(); folded != it->end();) {
    if (there.contains(*folded)) {
      ++folded;
    } else {
      folded = it->erase(folded);
      changed = true;
    }
  }
  if (it->isEmpty()) {
    m_folded.erase(it);
  }
  return changed;
}

QStringList ProjectFolds::folded(const QString& root) const {
  const auto it = m_folded.constFind(projectKey(root));
  if (it == m_folded.cend()) {
    return {};
  }
  QStringList list(it->cbegin(), it->cend());
  std::sort(list.begin(), list.end());
  return list;
}

QString ProjectFolds::toText() const {
  QJsonObject object;
  for (auto it = m_folded.cbegin(); it != m_folded.cend(); ++it) {
    QStringList list(it->cbegin(), it->cend());
    std::sort(list.begin(), list.end());
    object.insert(it.key(), QJsonArray::fromStringList(list));
  }
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

ProjectFolds ProjectFolds::fromText(const QString& text) {
  ProjectFolds folds;
  if (text.isEmpty()) {
    return folds;
  }
  const QJsonDocument document = QJsonDocument::fromJson(text.toUtf8());
  if (!document.isObject()) {
    return folds;
  }
  const QJsonObject object = document.object();
  for (auto it = object.constBegin(); it != object.constEnd(); ++it) {
    if (!it.value().isArray()) {
      continue;
    }
    for (const QJsonValue& folder : it.value().toArray()) {
      if (folder.isString()) {
        folds.setFolded(it.key(), folder.toString(), true);
      }
    }
  }
  return folds;
}

} // namespace mitcad
