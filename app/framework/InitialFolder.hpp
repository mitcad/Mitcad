// SPDX-License-Identifier: MIT
#pragma once

// The folder a design was first saved in (mitcad#7912,
// app/command-notes/initial-folder.md): with Preferences › Files and Saving ›
// Follow the initial folder on, Save As and Export start there.
//
// It is kept on this computer only (the application's settings,
// "initialFolders/<the design's key>"), never in the design, and whether the
// preference is on or not, so that turning it on later finds it. A design
// without a record (saved before there was one, or by somebody else) has the
// folder its file is in.
//
// Plain Qt Core and the design's key of framework/DesignTags, read by the
// unit test dialogFolderTests.

#include <QString>

class QSettings;

namespace mitcad::initial_folder {

// A design's file, and whether the user sees the folder it is in: not that
// of a MitCad Cloud working copy.
struct DesignPlace {
  QString file; // absolute; empty while the design has none
  bool local = true;
};

// The folder Save As and Export of the design start in; empty where they
// start as without the preference: no file yet, a working copy, or a first
// folder that is gone.
QString startFolder(const QSettings& settings, const DesignPlace& design);

// A save wrote the design to `saved`; it was at `previous` before. The first
// save in a local folder is the origin; Save As takes the origin along and
// leaves the record of the file it came from. Also forgets what was kept for
// another design's file that the save replaced.
void noteSaved(QSettings& settings, const DesignPlace& previous, const DesignPlace& saved);

// The design's file was moved or renamed in MitCad: its record goes along.
void noteMoved(QSettings& settings, const QString& from, const QString& to);

// Another design was written to `file` (a copy, a component saved as a
// design): what was kept for the file's name is not its own.
void forget(QSettings& settings, const QString& file);

} // namespace mitcad::initial_folder
