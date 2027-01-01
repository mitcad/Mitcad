// SPDX-License-Identifier: MIT
#pragma once

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>
#include <QVector>

#include "DocumentSnapshot.hpp"

namespace mitcad {

// Folders of the Browser's component rows (mitcad#2103): organization
// only, a name kept on each occurrence in one (`set_occurrence_folder`).
// A component's occurrences are listed with its folders first, in the
// order of their first occurrences or the one given to them (mitcad#8211),
// each with its occurrences in the
// model's order, then the occurrences in no folder in theirs. Plain Qt
// Core: what the Browser's rows, menus and drops share.
namespace browser_order {

// An occurrence among the occurrences of its parent: its path ("O1/O4"),
// name (Rail:1) and the folder it is in (empty: none).
struct Sibling {
  QString path;
  QString name;
  QString folder;
};

// The path of the occurrence an occurrence is placed in ("O1/O4": "O1";
// "O1": "", the root).
QString parentPath(const QString& path);

// The occurrences placed in the component of the occurrence `parent` (the
// root's for an empty path), in the model's order; empty when there is no
// such occurrence.
QVector<Sibling> siblingsIn(const DocumentSnapshot& snapshot, const QString& parent);

// The folders of these occurrences, in the order of their first
// occurrences: the Browser's order of the folders' rows until they are
// reordered (orderedFolders).
QStringList folderOrder(const QVector<Sibling>& siblings);

// The folders of one of a component's lists as the Browser shows them
// (mitcad#8211): `found`, in the order of their first rows, but those of
// `kept`, the order given to them (DocumentSnapshot::folderOrderOf), first
// and in that order.
QStringList orderedFolders(const QStringList& found, const QStringList& kept);

// The folders among the occurrences placed in the occurrence `parent` (empty:
// the root), as the Browser shows them.
QStringList foldersIn(const DocumentSnapshot& snapshot, const QString& parent);

// The `reorder_folder` command that puts the folders `moved` of a list just
// before the folder `anchor`, or just after it with `after`; empty when
// nothing changes. `shown` are the list's folder rows in their order, `kind`
// the model's name of the list, `kept` the order given before: a folder that
// has no row now (what is in it is in a construction set, or after the
// marker) keeps its place in it. The command names every folder, so that the
// model's order is the one the rows show.
QJsonObject folderReorderCommand(const QString& component, const QString& kind, const QStringList& shown,
                                 const QStringList& kept, const QStringList& moved, const QString& anchor, bool after);

// The paths of the occurrences in `folder` (empty: those in no folder), in
// the model's order: their order in the Browser.
QStringList groupOf(const QVector<Sibling>& siblings, const QString& folder);

// The name a New Folder proposes (mitcad#2103): Folder1, Folder2, …, the
// first one `taken` does not have.
QString newFolderName(const QStringList& taken);

// The folder commands that put these occurrences (paths) into `folder`, or
// into none with an empty `folder`, leaving out those already there; one
// undo step together (runModelCommands).
QJsonArray occurrenceFolderCommands(const QVector<Sibling>& siblings, const QStringList& paths,
                                    const QString& folder);

// The same for bodies (uids) of a component's Bodies folder: `folders` has
// each body's folder now (empty: none), by uid.
QJsonArray bodyFolderCommands(const QHash<QString, QString>& folders, const QStringList& bodies,
                              const QString& folder);

// The same for a component's sketches (`sketches`) or construction features
// (mitcad#7754), by uid: set_sketch_folder or set_construction_folder.
QJsonArray featureFolderCommands(bool sketches, const QHash<QString, QString>& folders, const QStringList& features,
                                 const QString& folder);

// The order of the occurrences among their siblings (mitcad#2104): the
// row before (`step` -1) or after (+1) `path` in its group (its folder, or
// the rows in no folder) in the Browser's order; empty at the group's end,
// where Move Up or Move Down cannot go.
QString neighbor(const QVector<Sibling>& siblings, const QString& path, int step);

// The model commands that put the occurrences `moved` (paths of siblings,
// in the order they keep) into the group `folder` (empty: no folder) just
// before the row `anchor` of that group, or just after it with `after`, or
// at the group's end without an anchor: the folder commands of those that
// change their folder, then one `reorder_occurrence`. The folders keep
// their places among the folders (the order of their first occurrences): a
// folder's occurrences are placed together where its first one is; rows in
// no folder keep the order of the others. Empty when nothing changes; one
// undo step together (runNamedModelCommands).
QJsonArray moveCommands(const QVector<Sibling>& siblings, const QStringList& moved, const QString& folder,
                        const QString& anchor, bool after);

// A parent change by a drag (mitcad#3194): component rows dropped onto
// another parent's row or the root's go there by the model's
// `reparent_occurrence`, as Move to Component moves them, with the model's
// own checks (core/model-api/src/reference/assemblies.md "Moving an occurrence to
// another parent").

// What the model says of one parent for the occurrences dragged: whether
// they may go into it, and each reason why not, in the model's English.
struct ParentVerdict {
  bool eligible = false;
  QStringList reasons;
};

// The model's answer for every parent the dragged occurrences could go
// into, by the parent's occurrence path ("O1/O4"; "" the root).
struct ParentVerdicts {
  QHash<QString, ParentVerdict> parents;
  // Why the occurrences cannot move at all; refuses every parent.
  QStringList problems;
  // The verdict on `parent`: refused with `problems` when there are any; a
  // parent the model did not list is refused without a reason.
  ParentVerdict of(const QString& parent) const;
};

// The `reparent_occurrence` query for `occurrences` (the first one first,
// the others in `with`): with its `destinations`; with `parent` also the
// `plan` of the move into that parent.
QJsonObject reparentQuery(const QStringList& occurrences);
QJsonObject reparentQuery(const QStringList& occurrences, const QString& parent);
// The `reparent_occurrence` command that moves `occurrences` into the
// parent at `parent` (one undo step).
QJsonObject reparentCommand(const QStringList& occurrences, const QString& parent);
// The other members of the rigid groups that hold the queried occurrences
// (the answer's `rigid_group`), by path: what Move to Component offers to
// move with them.
QStringList rigidGroup(const QJsonObject& answer);
// The verdicts of a `reparent_occurrence` query's answer: its
// `destinations` by their `occurrence`, and its `problems`.
ParentVerdicts parentVerdicts(const QJsonObject& answer);
// Whether the move the query with `parent` planned may go ahead: its plan
// eligible and no blockers; `problems` gets the blockers (the answer's
// `problems` and its plan's), which may be empty when the plan is refused
// without saying why.
bool planAllows(const QJsonObject& answer, QStringList* problems);

} // namespace browser_order
} // namespace mitcad
