// SPDX-License-Identifier: MIT
#include "DesignFolds.hpp"

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLatin1Char>
#include <QLatin1String>
#include <QSettings>
#include <QStringList>
#include <QtGlobal>

#include "../framework/DesignTags.hpp"

namespace mitcad {

namespace {

constexpr const char* kGroup = "designFolds";

QString settingKey(const QString& name) { return QStringLiteral("%1/%2").arg(QLatin1String(kGroup), name); }
QString orderKey() { return settingKey(QStringLiteral("order")); }

QJsonArray keysWith(const QHash<QString, bool>& states, bool state) {
  QStringList keys = states.keys(state);
  keys.sort();
  return QJsonArray::fromStringList(keys);
}

void readKeys(const QJsonValue& list, bool state, QHash<QString, bool>& into) {
  for (const QJsonValue& key : list.toArray()) {
    if (const QString text = key.toString(); !text.isEmpty()) {
      into.insert(text, state);
    }
  }
}

QJsonArray sortedKeys(const QSet<QString>& keys) {
  QStringList sorted(keys.cbegin(), keys.cend());
  sorted.sort();
  return QJsonArray::fromStringList(sorted);
}

QSet<QString> keysOf(const QJsonValue& list) {
  QSet<QString> keys;
  for (const QJsonValue& key : list.toArray()) {
    if (const QString text = key.toString(); !text.isEmpty()) {
      keys.insert(text);
    }
  }
  return keys;
}

} // namespace

bool designFoldsRemembered() { return qgetenv("MITCAD_REMEMBER_DESIGN_FOLDS").trimmed() != "0"; }

QString DesignFolds::groupKey(const QString& name, const QString& firstFeature) {
  return name + QLatin1Char('|') + firstFeature;
}

QString DesignFolds::groupName(const QString& key) {
  // A name may have a | of its own; a feature's uid has none.
  const qsizetype at = key.lastIndexOf(QLatin1Char('|'));
  return at < 0 ? key : key.left(at);
}

QString DesignFolds::toText() const {
  QJsonObject object;
  const auto add = [&object](const QString& name, const QJsonArray& keys) {
    if (!keys.isEmpty()) {
      object.insert(name, keys);
    }
  };
  add(QStringLiteral("open"), keysWith(rows, true));
  add(QStringLiteral("folded"), keysWith(rows, false));
  add(QStringLiteral("openGroups"), keysWith(groups, false));
  add(QStringLiteral("foldedGroups"), keysWith(groups, true));
  add(QStringLiteral("openMountSets"), sortedKeys(openMountSets));
  add(QStringLiteral("openMounts"), sortedKeys(openMounts));
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

DesignFolds DesignFolds::fromText(const QString& text) {
  DesignFolds folds;
  const QJsonObject object = QJsonDocument::fromJson(text.toUtf8()).object();
  readKeys(object.value(QStringLiteral("open")), true, folds.rows);
  readKeys(object.value(QStringLiteral("folded")), false, folds.rows);
  readKeys(object.value(QStringLiteral("openGroups")), false, folds.groups);
  readKeys(object.value(QStringLiteral("foldedGroups")), true, folds.groups);
  folds.openMountSets = keysOf(object.value(QStringLiteral("openMountSets")));
  folds.openMounts = keysOf(object.value(QStringLiteral("openMounts")));
  return folds;
}

DesignFolds DesignFolds::load(const QSettings& settings, const QString& path) {
  const QString key = designSettingsKey(path);
  return key.isEmpty() ? DesignFolds() : fromText(settings.value(settingKey(key)).toString());
}

void DesignFolds::save(QSettings& settings, const QString& path) const {
  const QString key = designSettingsKey(path);
  if (key.isEmpty()) {
    return;
  }
  const QStringList before = settings.value(orderKey()).toStringList();
  QStringList order = before;
  order.removeAll(key);
  if (isEmpty()) {
    settings.remove(settingKey(key));
  } else {
    settings.setValue(settingKey(key), toText());
    order.append(key);
    while (order.size() > kKeptDesigns) {
      settings.remove(settingKey(order.takeFirst()));
    }
  }
  if (order.isEmpty()) {
    settings.remove(orderKey());
  } else if (order != before) {
    settings.setValue(orderKey(), order);
  }
}

} // namespace mitcad
