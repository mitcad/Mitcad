// SPDX-License-Identifier: MIT
#pragma once

// Export on Save (mitcad#7241, app/command-notes/export-on-save.md): a
// design writes its STEP, STL or 3MF file on each save. The design keeps
// the formats, their options and a folder of its own; here is what this
// computer keeps for a design (the application's settings,
// "exportOnSave/<the design's key>") and the words the user reads:
//
// - `folder`: a folder outside the design's own folder and its project,
//   chosen here. It is never in the design: a design from somebody else
//   writes outside its own folder only once this user chose where.
// - by format the file written last (`path`, `sha256`, and `signature`,
//   the model's word for what it was made of): a file with that content is
//   MitCad's own, and one that would come out the same is not written
//   again. `replace`: the user let the file at that path be replaced,
//   whoever wrote it, so that it is asked once.
//
// Plain Qt Core, read by the unit test export_on_save.

#include <optional>

#include <QJsonObject>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad::export_on_save {

// This computer's record of a design. Every function takes the design's
// file; none does anything without one.
QString chosenFolder(const QSettings& settings, const QString& design);
// An empty folder forgets it; another one is also the last one used.
void setChosenFolder(QSettings& settings, const QString& design, const QString& folder);
// The folder chosen last for any design, which a design that has none is
// offered; empty when it is gone.
QString lastFolder(const QSettings& settings);
// The files written last, by format, as `write_export_on_save` takes them
// (`written`).
QJsonObject writtenFiles(const QSettings& settings, const QString& design);
// Takes what became of a save's files (the command's answer): those
// written are the last ones now.
void noteWritten(QSettings& settings, const QString& design, const QJsonObject& answer);
// The user lets the files the answer calls foreign be replaced.
void allowReplacing(QSettings& settings, const QString& design, const QJsonObject& answer);
// Save As: the file of that name was another design's until now, so what
// is known of it goes, and a folder of this computer is asked again.
void forget(QSettings& settings, const QString& design);

// Where a folder chosen for a design is kept.
struct FolderPlace {
  // The model's `folder`: {"in": "beside" | "design" | "project" |
  // "computer", "path"}.
  QJsonObject folder;
  // The folder kept on this computer; only with "computer".
  QString chosen;
  bool operator==(const FolderPlace& other) const { return folder == other.folder && chosen == other.chosen; }
};
// `project`: the folder of the design's project, or empty. A folder inside
// the design's own folder or its project is kept in the design, relative to
// it; any other on this computer. `workingCopy`: the design is in a MitCad
// Cloud working copy, whose folder the user does not see: every folder is
// this computer's. The same for a design without a file yet.
FolderPlace placeOf(const QString& folder, const QString& design, const QString& project, bool workingCopy);
// The folder in words: "Beside the design", "exports, in the design's
// folder", the path of a folder of this computer, or that none is chosen.
QString folderText(const FolderPlace& place);
// Whether the design's files need a folder that is not chosen yet.
bool needsFolder(const FolderPlace& place, bool workingCopy);

// What a save's files came to, in words.
struct Outcome {
  QStringList written; // the files' names
  QStringList foreign;
  QStringList failed;
  // Failed for want of a folder of this computer.
  bool folderWanted = false;
  bool rolledBack = false;
  // One sentence or a few for the status bar; empty when there is nothing
  // to say (nothing changed, or the run was stopped).
  QString text;
  // Every file that was not written, with its reason, its path and the
  // system's or the model's own words; empty when none failed.
  QString details;
  bool problem() const { return !failed.isEmpty() || !foreign.isEmpty(); }
};
// `answer`: write_export_on_save's.
Outcome outcomeOf(const QJsonObject& answer, const QString& design);
// No folder is chosen on this computer yet for these formats of the design:
// as outcomeOf says it, for a design whose files were not tried.
QJsonObject folderNotChosen(const QStringList& formats);

} // namespace mitcad::export_on_save
