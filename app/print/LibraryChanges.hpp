// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

// A setting in which a design's copy differs from its library item
// (mitcad#7111): its key, for a key kept per slicer the slicer, and the
// library's value (null: the library sets none).
struct LibraryChange {
  QString key;
  QString slicer;
  QJsonValue library;
};

// What a design's copy of a library item changes from it, as the model
// compared them (`library_items`' `changes`; the app compares nothing).
// Without a library item (`compared` false: the design's own item, a
// library's own) nothing is marked. Plain Qt Core.
struct LibraryChanges {
  bool compared = false;
  QString place; // where the library item is, by id: user, project or mitcad (built-in)
  QString name;  // the library item's name as shown
  QVector<LibraryChange> changes;

  bool isEmpty() const { return changes.isEmpty(); }
  // The change of a key (of a slicer's entry of it); null when none.
  const LibraryChange* find(const QString& key, const QString& slicer = QString()) const;
  // The library's values of every change, by key, as one editing command
  // takes them (null clears): `values` are the copy's, whose entries of
  // other slicers stay in a key kept per slicer, and `dialects` the
  // slicers that have such a key (a plain text is the value of them all).
  QJsonObject resetValues(const QJsonObject& values, const QHash<QString, QStringList>& dialects) const;

  // What the form says of them, each place in a sentence of its own:
  // "3 changes from My library's Fine", "3 changes from the built-in Fine"
  // (empty without changes); ↺'s tooltip "Back to My library's value: 2";
  // Changed only's note "My library: 2". `value`: the library's in plain
  // words.
  QString summary() const;
  QString resetText(const QString& value) const;
  QString note(const QString& value) const;
};

// The `changes` of a `library_items` row of a copy, its library item in
// `place` (its id) under the shown name `name`.
LibraryChanges libraryChangesOf(const QJsonArray& changes, const QString& place, const QString& name);

// An item's name in a list or picker: "* Fine" for a design's copy with
// changes. Shown only, never stored, nor in the logs.
QString changedItemName(const QString& name, bool changed);

} // namespace mitcad
