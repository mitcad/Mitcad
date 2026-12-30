// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad {

struct DocumentSnapshot;

// What the timeline's cells of Mount Component stand for (mitcad#4578,
// mitcad#7328; app/command-notes/mount-operation-cell.md), read from the
// snapshot's build_mounts answer: the mounts one operation made (a Count
// set, a pattern's copies, one panel's series), and the items of one mount
// in words. The strip, the History list and the list on hover (MountCard)
// show the same from here.

// An item of a mount: a row of the list on hover and of the History list's
// tree.
struct MountItem {
  // Setup: a mount setup frame of the component; ComponentFeature: a
  // feature of a copy the mount made (mitcad#4578). Neither is the mount's
  // own: they are edited directly. Mount: one mount of an operation
  // (mitcad#7328), by its component, the other items under it.
  enum class Kind { Joint, Point, Hole, Component, Hardware, Setup, ComponentFeature, Mount };
  Kind kind = Kind::Joint;
  QString text;
  // Its text in the logs where that is not `text` (mitcad#7050: a mount
  // setup frame's stored name); empty otherwise. logText().
  QString logged;
  QString icon;
  // A feature's uid (Joint, Point, Hole; Hardware: its derived part), or
  // the component's (Component).
  QString uid;
  // The features the row marks in the view while the pointer is on it
  // (Hardware: its derived part and its joint).
  QStringList features;
  // The component's occurrence path (Component, Hardware), for the bodies'
  // preview.
  QString occurrence;
  // The mount the row is of: the mounted component's uid and name, and its
  // joint (the cell's feature).
  QString mount;
  QString mountName;
  QString mountJoint;
  // The colour of the component the row belongs to: its index into the
  // component palette (ComponentColors.hpp), -1 for none (the root's).
  int colour = -1;
  const QString& logText() const { return logged.isEmpty() ? text : logged; }
};

// A mount as build_mounts lists it, by its joint's uid or its mounted
// component's; empty when there is none.
QJsonObject mountOfJoint(const DocumentSnapshot& snapshot, const QString& joint);
QJsonObject mountOfComponent(const DocumentSnapshot& snapshot, const QString& component);

// A placed piping component's cell, an entry of build_piping_cells, as the
// mounts' own entries are read (DocumentSnapshot::buildMounts): `joint` the
// feature the cell stands at, `component` the occurrence's uid, which no
// component has, so that nothing takes it for a mounted component's, and
// `placed` the component. isPipingCell tells the two apart.
QJsonObject pipingCell(const QJsonObject& cell);
bool isPipingCell(const QJsonObject& mount);
// The path of the occurrence a piping cell is of, from the root.
QString pipingCellPath(const QJsonObject& mount);
// The piping cell a feature is in, by any feature it holds; empty for none.
QJsonObject pipingCellOf(const DocumentSnapshot& snapshot, const QString& feature);
// Every feature a cell stands for, its head first.
QStringList mountFeatures(const QJsonObject& mount);

// The items of a mount, in the order the list shows them: its joint, its
// points, its holes, the component (and, alone, the set it is in), the
// component's setup and a copy's features, the fasteners. `inTree`: the
// mount's rows under its component in an operation's tree, which says the
// set itself.
QVector<MountItem> mountItems(const DocumentSnapshot& snapshot, const QJsonObject& mount, bool inTree);

// The row of one mount of an operation, named `name` (its component's
// occurrence): it stands for the component and everything the mount made.
MountItem mountRow(const DocumentSnapshot& snapshot, const QJsonObject& mount, const QString& name);

// The mounts of one operation; none for a mount alone.
struct MountOperation {
  QString key;         // the first mount's component
  QString kind;        // repeat, pattern or series
  QString name;        // the first mount's component's name
  QStringList mounts;  // the mounted components, the first one first
  bool isValid() const { return mounts.size() > 1; }
  // A click on its cell edits it: a Count set, edited as one.
  bool edited() const { return kind == QLatin1String("repeat"); }
};
// The operation the mounted component is in.
MountOperation mountOperation(const DocumentSnapshot& snapshot, const QString& component);

// A mounted component's row: its first occurrence's name (Bracket:1), its
// own name when it is placed nowhere. Every component's in one walk.
QHash<QString, QString> firstOccurrenceNames(const DocumentSnapshot& snapshot);

// The text of a cell of `count` mounts: "Mount Bracket", "Mount Bracket ×
// 5"; and the cell's name in the logs: "Bracket", "Bracket x5".
QString mountCellText(const QString& name, int count);
QString mountCellLogName(const QString& name, int count);
// A piping cell's: "Piping Press Elbow 90°".
QString pipingCellText(const QString& name);

} // namespace mitcad
