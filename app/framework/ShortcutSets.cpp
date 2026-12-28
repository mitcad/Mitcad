// SPDX-License-Identifier: MIT
#include "ShortcutSets.hpp"

#include <algorithm>
#include <utility>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QRegularExpression>
#include <QSettings>

namespace mitcad {
namespace {

// One value, so that the sets and the one in use are saved together.
const QString kShortcutSetsKey = QStringLiteral("shortcutSets/state");

QJsonObject toJson(const ShortcutOverrides& keys) {
  QJsonObject object;
  for (auto it = keys.cbegin(); it != keys.cend(); ++it) object.insert(it.key(), it.value());
  return object;
}

ShortcutOverrides fromJson(const QJsonObject& object) {
  ShortcutOverrides keys;
  for (auto it = object.constBegin(); it != object.constEnd(); ++it) keys.insert(it.key(), it.value().toString());
  return keys;
}

bool sameName(const QString& a, const QString& b) {
  return shortcutSetNameOf(a).compare(shortcutSetNameOf(b), Qt::CaseInsensitive) == 0;
}

} // namespace

QString builtInShortcutSetName() { return QCoreApplication::translate("ShortcutSets", "MitCad Default"); }

QString customShortcutSetName() { return QCoreApplication::translate("ShortcutSets", "Custom"); }

QString shortcutSetNameOf(const QString& typed) { return typed.simplified(); }

ShortcutSetNameProblem shortcutSetNameProblem(const QString& name, const QStringList& taken) {
  if (shortcutSetNameOf(name).isEmpty()) return ShortcutSetNameProblem::Blank;
  const auto same = [&name](const QString& other) { return sameName(name, other); };
  // In English too: the interface's language can change later.
  if (same(builtInShortcutSetName()) || same(QStringLiteral("MitCad Default")) ||
      std::any_of(taken.cbegin(), taken.cend(), same)) {
    return ShortcutSetNameProblem::Taken;
  }
  return ShortcutSetNameProblem::None;
}

QString freeShortcutSetName(const QString& wanted, const QStringList& taken) {
  if (shortcutSetNameProblem(wanted, taken) == ShortcutSetNameProblem::None) return shortcutSetNameOf(wanted);
  // "Custom 2" goes on as "Custom 3", not as "Custom 2 2".
  static const QRegularExpression number(QStringLiteral(" [0-9]+$"));
  const QString stem = shortcutSetNameOf(wanted).remove(number);
  for (int next = 2;; ++next) {
    const QString name = QStringLiteral("%1 %2").arg(stem).arg(next);
    if (shortcutSetNameProblem(name, taken) == ShortcutSetNameProblem::None) return name;
  }
}

ShortcutSets ShortcutSets::load(const QSettings& settings) {
  ShortcutSets sets;
  const QJsonObject state = QJsonDocument::fromJson(settings.value(kShortcutSetsKey).toString().toUtf8()).object();
  const QJsonArray stored = state.value(QStringLiteral("sets")).toArray();
  for (const QJsonValue& value : stored) {
    const QJsonObject set = value.toObject();
    const QString name = set.value(QStringLiteral("name")).toString();
    if (shortcutSetNameOf(name).isEmpty() || sets.names().contains(name)) continue;
    sets.m_sets.append(
        {name, fromJson(set.value(QStringLiteral("keys")).toObject()), set.value(QStringLiteral("synced")).toBool()});
  }
  sets.select(state.value(QStringLiteral("selected")).toString());
  const QJsonValue active = state.value(QStringLiteral("active"));
  sets.m_activeKnown = active.isObject();
  sets.m_active = fromJson(active.toObject());
  return sets;
}

void ShortcutSets::save(QSettings& settings) const {
  QJsonArray sets;
  for (const ShortcutSet& set : m_sets) {
    QJsonObject object{{QStringLiteral("name"), set.name}, {QStringLiteral("keys"), toJson(set.keys)}};
    if (set.synced) object.insert(QStringLiteral("synced"), true);
    sets.append(object);
  }
  QJsonObject state{{QStringLiteral("selected"), m_selected}, {QStringLiteral("sets"), sets}};
  if (m_activeKnown) state.insert(QStringLiteral("active"), toJson(m_active));
  settings.setValue(kShortcutSetsKey, QString::fromUtf8(QJsonDocument(state).toJson(QJsonDocument::Compact)));
}

QStringList ShortcutSets::names() const {
  QStringList names;
  for (const ShortcutSet& set : m_sets) names.append(set.name);
  return names;
}

ShortcutOverrides ShortcutSets::keys(const QString& name) const {
  for (const ShortcutSet& set : m_sets) {
    if (set.name == name) return set.keys;
  }
  return {};
}

void ShortcutSets::put(const QString& name, const ShortcutOverrides& keys) {
  for (ShortcutSet& set : m_sets) {
    if (set.name != name) continue;
    set.keys = keys;
    set.synced = false;
    return;
  }
  m_sets.append({name, keys, false});
}

void ShortcutSets::select(const QString& name) { m_selected = names().contains(name) ? name : QString(); }

void ShortcutSets::setActive(const ShortcutOverrides& active) {
  m_active = active;
  m_activeKnown = true;
}

void ShortcutSets::renameKeys(const std::function<QString(const QString& key)>& renamed) {
  const auto rename = [&renamed](ShortcutOverrides& keys) {
    ShortcutOverrides next;
    ShortcutOverrides moved;
    for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
      const QString key = renamed(it.key());
      if (key == it.key()) next.insert(key, it.value());
      else moved.insert(key, it.value());
    }
    // A key the command has under its own id stays, as in the settings.
    for (auto it = moved.cbegin(); it != moved.cend(); ++it) {
      if (!next.contains(it.key())) next.insert(it.key(), it.value());
    }
    keys = next;
  };
  rename(m_active);
  for (ShortcutSet& set : m_sets) rename(set.keys);
}

bool ShortcutSets::follow(const ShortcutOverrides& active, ShortcutsFrom from,
                          const std::function<bool(const QString& key)>& locked) {
  if (m_activeKnown && active == m_active) return false;
  // A clean install: nothing to keep.
  if (!m_activeKnown && active.isEmpty()) return false;
  const auto own = [&locked](const ShortcutOverrides& keys) {
    ShortcutOverrides users;
    for (auto it = keys.cbegin(); it != keys.cend(); ++it) {
      if (!locked || !locked(it.key())) users.insert(it.key(), it.value());
    }
    return users;
  };
  const ShortcutOverrides now = own(active);
  const bool changed = !m_activeKnown || now != own(m_active);
  setActive(active);
  // The organization's keys alone, or the set's own keys again.
  if (!changed || now == own(keys(m_selected))) return true;
  if (now.isEmpty()) {
    m_selected.clear();
    return true;
  }
  const auto same = std::find_if(m_sets.cbegin(), m_sets.cend(),
                                 [&](const ShortcutSet& set) { return own(set.keys) == now; });
  if (same != m_sets.cend()) {
    m_selected = same->name;
    return true;
  }
  if (from == ShortcutsFrom::Sync) {
    for (ShortcutSet& set : m_sets) {
      if (set.name != m_selected || !set.synced) continue;
      set.keys = active;
      return true;
    }
  }
  const QString wanted = from == ShortcutsFrom::Import ? QCoreApplication::translate("ShortcutSets", "Imported")
                         : from == ShortcutsFrom::Sync ? QCoreApplication::translate("ShortcutSets", "Synced")
                                                       : customShortcutSetName();
  const QString name = freeShortcutSetName(wanted, names());
  m_sets.append({name, active, from == ShortcutsFrom::Sync});
  m_selected = name;
  return true;
}

} // namespace mitcad
