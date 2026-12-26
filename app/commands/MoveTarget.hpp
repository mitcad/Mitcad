// SPDX-License-Identifier: MIT
#pragma once

// A component move belongs to the picked occurrence's parent: the active
// component, one below or above it (mitcad#2302, mitcad#2724), or one in
// another branch of the assembly (mitcad#3196); the active component stays
// active. The parent's occurrence on the picked path is its frame.
// Plain Qt Core on the `components` query's occurrence tree (`occurrences`:
// nodes with `uid`, `component`, `world` and `children`).

#include <optional>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace mitcad::cmd {

// The node of the tree at an occurrence path ("O1/O4"); empty when the
// path leads nowhere (and for "", the root, which has no node).
QJsonObject occurrenceNodeAt(const QJsonArray& tree, const QString& path);

// The component placed at the path; "C0" (the root) for "", empty when
// the path leads nowhere.
QString componentAtPath(const QJsonArray& tree, const QString& path);

// The path of the occurrence a path's occurrence is placed in: the path
// without its last step ("" for an occurrence placed in the root).
QString parentPathOf(const QString& path);

// How many occurrences of the component the tree shows (every place it
// is seen at, through the occurrences of its parents too).
int occurrenceCountOf(const QJsonArray& tree, const QString& component);

// Where a Move/Copy of the occurrences at `paths` works, `home` being the
// component it starts in (the active one):
// `component` is the component that places the first picked occurrence
// ("C0" for one placed in the root) and `parentPath` is that parent's
// occurrence on the picked path ("" for the root), wherever the parent is
// in the tree. A path that leads nowhere stays with `home` for the model
// to reject. `mixed`: the occurrences need different components, which
// one feature cannot move.
struct MoveTarget {
  QString component;
  QString parentPath;
  bool mixed = false;
};
MoveTarget moveTargetOf(const QStringList& paths, const QString& home, const QJsonArray& tree);

// The occurrence path whose placement (`world`) is the frame of a move in
// `component`: the parent occurrence of the first of `paths` placed in
// `component` (the occurrence on the picked path, so that a component
// placed twice is drawn where it was picked), else `context`, the
// occurrence the move's definition says it is seen at (mitcad#6481), while
// that places the component, else the component's first occurrence in the
// tree, shown or hidden: the one the model takes the move's other points
// through, so that the panel and the model agree; empty for the root or
// when the tree has none.
QString frameOccurrenceOf(const QStringList& paths, const QString& component, const QJsonArray& tree,
                          const QString& context = QString());

// The `context` of a new move of bodies or faces of `component` picked at
// `paths` (mitcad#6494): the first path that places the component, so that
// the move is seen, turned and measured at the copy it was picked at; with
// no such path where the component is seen (contextPathToWrite). Empty for
// the component's first occurrence, which the model takes for a definition
// without a context, and for the root.
QString pickedContextOf(const QStringList& paths, const QString& component, const QJsonArray& tree);

// --- The paths a move's definition records (mitcad#2307)

// The `<key>_occurrence` a move's point or axis picked at `path` is
// written with, for a move in `component` drawn at `frame` (the
// occurrence of `component` whose placement is the move's frame,
// frameOccurrenceOf; empty for the root and for a move of components,
// whose frame the moved occurrences' parent gives): none for geometry of
// that component at `frame` (or at any of its occurrences when `frame` is
// empty), else the path, "" (the root) for a root-level pick of a move
// that works in a deeper component, so that the model reads it in the
// design's coordinates, not as the move's own component's. The move's own
// geometry picked through another occurrence of a component placed more
// than once (Bodies with the second copy's vertex picked, mitcad#3409)
// keeps that path, so that the model takes the move's other points
// through the copy the pick was shown in.
std::optional<QString> pickedOccurrenceToWrite(const QString& path, const QString& component, const QString& frame,
                                               const QJsonArray& tree);

// A `move_occurrence`'s `parent_occurrence`: the occurrence of
// `component` (the moved occurrences' parent) the first of `paths` is
// placed in, when that component is used more than once, so that the
// model takes root-level points through the occurrence the parts were
// picked in; empty for the root, a component used once, or no such path.
QString parentOccurrenceToWrite(const QStringList& paths, const QString& component, const QJsonArray& tree);

// A moved occurrence's path as an edit loads it: `uid` under the recorded
// `parentOccurrence` when the tree has it there, else `fallback` (its
// first path), so that the edit keeps the occurrence it was picked in.
QString loadedOccurrencePath(const QString& uid, const QString& parentOccurrence, const QString& fallback,
                             const QJsonArray& tree);

} // namespace mitcad::cmd
