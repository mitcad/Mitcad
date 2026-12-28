// SPDX-License-Identifier: MIT
#include "LibraryChanges.hpp"

#include <QObject>

namespace mitcad {

const LibraryChange* LibraryChanges::find(const QString& key, const QString& slicer) const {
  for (const LibraryChange& change : changes) {
    if (change.key == key && change.slicer == slicer) {
      return &change;
    }
  }
  return nullptr;
}

QJsonObject LibraryChanges::resetValues(const QJsonObject& values, const QHash<QString, QStringList>& dialects) const {
  QJsonObject reset;
  for (const LibraryChange& change : changes) {
    if (change.slicer.isEmpty()) {
      reset.insert(change.key, change.library.isUndefined() ? QJsonValue() : change.library);
      continue;
    }
    // One slicer's entry of the value: the others stay.
    const QJsonValue before = reset.contains(change.key) ? reset.value(change.key) : values.value(change.key);
    QJsonObject entries = before.toObject();
    if (before.isString()) {
      for (const QString& dialect : dialects.value(change.key)) {
        entries.insert(dialect, before.toString());
      }
    }
    const QString preset = change.library.toString();
    if (preset.isEmpty()) {
      entries.remove(change.slicer);
    } else {
      entries.insert(change.slicer, preset);
    }
    reset.insert(change.key, entries.isEmpty() ? QJsonValue() : QJsonValue(entries));
  }
  return reset;
}

QString LibraryChanges::summary() const {
  if (changes.isEmpty()) {
    return QString();
  }
  const int count = static_cast<int>(changes.size());
  if (place == QLatin1String("user")) {
    return QObject::tr("%n change(s) from My library's %1", nullptr, count).arg(name);
  }
  if (place == QLatin1String("project")) {
    return QObject::tr("%n change(s) from this project's %1", nullptr, count).arg(name);
  }
  return QObject::tr("%n change(s) from the built-in %1", nullptr, count).arg(name);
}

QString LibraryChanges::resetText(const QString& value) const {
  if (place == QLatin1String("user")) {
    return QObject::tr("Back to My library's value: %1").arg(value);
  }
  if (place == QLatin1String("project")) {
    return QObject::tr("Back to this project's value: %1").arg(value);
  }
  return QObject::tr("Back to the built-in value: %1").arg(value);
}

QString LibraryChanges::note(const QString& value) const {
  if (place == QLatin1String("user")) {
    return QObject::tr("My library: %1").arg(value);
  }
  if (place == QLatin1String("project")) {
    return QObject::tr("This project: %1").arg(value);
  }
  return QObject::tr("Built-in: %1").arg(value);
}

LibraryChanges libraryChangesOf(const QJsonArray& changes, const QString& place, const QString& name) {
  LibraryChanges library;
  library.compared = true;
  library.place = place;
  library.name = name;
  for (const QJsonValue& value : changes) {
    const QJsonObject change = value.toObject();
    const QString key = change.value(QStringLiteral("key")).toString();
    if (!key.isEmpty()) {
      library.changes.append(LibraryChange{key, change.value(QStringLiteral("slicer")).toString(),
                                           change.value(QStringLiteral("library"))});
    }
  }
  return library;
}

QString changedItemName(const QString& name, bool changed) { return changed ? QStringLiteral("* ") + name : name; }

} // namespace mitcad
