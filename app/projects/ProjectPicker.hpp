// SPDX-License-Identifier: MIT
#pragma once

// The project picker (mitcad#174, mitcad#176): a place, a design or a
// project chosen among the projects MitCad remembers and those of the
// projects folder (readProjects on a thread of its own; the Projects panel
// lists only the open ones since mitcad#2469), each by the name the panel
// shows, with its Local or Cloud icon and
// its folder and remote's address in the tooltip, instead of a file or
// folder dialog. A secondary button (Another Folder..., Another File...)
// leaves the choice to the caller's file or folder dialog, for what is
// outside the listed projects. Open Project's lists Browse Community…
// beside it while MitCad Cloud is on (mitcad#2978): the Start page's
// Community, the caller's to show.
//
//   Place:   a project and a folder in it, and a design's name typed in
//            the dialog (a clash with a file there shown inline): Save to
//            Project, Save As, Version History's Save Copy As.
//   Design:  a design of a project (Insert Component), or several with
//            `multiple` (mitcad#5090: Ctrl+click and Shift+click select
//            more design rows, the project and folder rows are not
//            selectable then; a double-click takes that design alone).
//   Project: a project (Open Project).
//
// The projects show at once when earlier reads found them (mitcad#5090,
// ProjectsReadCache.hpp: the Projects panel's, the Start page's, the
// picker's last opening); the picker reads them again behind them and
// rebuilds the rows only when what they show changed, keeping what is
// open, current and selected ("Reading the projects…" only while nothing
// is known). Logs: "Project picker <title>: shown from earlier reads, <n>
// projects, read again", "Project picker <title>: projects read in <n> ms:
// <folder> project_tree <n> ms, presets <n> ms, unchanged | ..."
// (readTimesText), "Project picker <title>: read again, unchanged"
// ("changed", then the rows' lines again).
//
// Only projects with versions are offered for a place or a design (no
// project without versions, none whose folder is missing); Open Project
// also lists projects without versions (their history starts there).
//
// For the UI tests (app/COMMANDS.md, "Logs that UI tests read"): "Project
// picker <title>: <n> projects: <name> (local) | <name> (cloud) | ..." once
// read, after a line "Project picker project <key>: <kind>, <root>" per
// project (the key: its name, or its folder when another listed project
// has the same name); "Project picker row <key> at x,y" for the rows in
// sight (keys: "<key>", "<key>/<folder>/", "<key>/<design path>"),
// "Project picker name at x,y", "Project picker button <text> at x,y"
// (main window coordinates); "Project picker selected <key>"; "Project
// picker target <key>/<path>: free" ("exists", "invalid"); "Project
// picker <title>: chose <path>" ("chose <n> designs: <path> | <path>",
// "another folder", "another file", "new project", "browse community",
// "cancelled"); with several designs "Project picker chosen <n>: <key> |
// <key>" ("chosen 0: none") as the selection changes.
//
// New Folder (Place, mitcad#1649): a folder made in the selected project or
// folder, named in place in the list as the Projects panel's New Folder is
// (New Folder, New Folder 2, ...): Enter makes it with the caller's
// `makeFolder` (the panel's create_folder, a version of its own), Esc or
// the focus elsewhere takes the row away. A refusal is shown below the row
// and the editor stays. Logs: "Project picker New Folder: enabled"
// ("disabled: <why>"; when it changes), "Project picker: naming a new
// folder in <key>: <name>" (the editor open, also again after a refusal),
// "Project picker: New Folder <key>/<path>" (made), "Project picker: New
// Folder refused (<class>): <message>", "Project picker: New Folder
// cancelled" ("not made" when the write failed or was cancelled).

#include <functional>
#include <optional>

#include <QString>
#include <QStringList>

class QWidget;

namespace mitcad {

// What the caller's `makeFolder` did: made, or refused with the core's
// error class and its message in words (shown in the picker); neither when
// the write failed or was cancelled and was told already.
struct ProjectFolderMade {
  bool made = false;
  QString errorClass; // exists, invalid_path, locked, ...
  QString message;
};

struct ProjectPickerOptions {
  enum class Mode { Place, Design, Project };
  Mode mode = Mode::Place;
  QString title;      // the window's title
  QString text;       // what the dialog asks, above the list
  QString acceptText; // the accept button's text ("&Move", "&Save", "&Insert", "&Open")
  QString otherText;  // the secondary button ("&Another Folder...", "&Another File..."; "" none)
  // Place: a button for a project that does not exist yet ("&New Project...";
  // "" none), left of the secondary button (mitcad#503: Save to Project).
  QString newProjectText;
  // A button for MitCad Cloud's community ("Browse &Community…"; "" none),
  // beside the secondary button (mitcad#2978: Open Project).
  QString communityText;
  // The project selected at first ("" the first listed), listed first; and
  // (Place) the folder in it, relative to it ("" its top). Design: the
  // project is listed first and expanded.
  QString root;
  QString folder;
  // Place: the name offered (without .mitcad).
  QString name;
  // Place: a file that is no clash (the design's own file for Save As);
  // Design: a design not offered (the open design). Absolute; "" none.
  QString ownFile;
  // Place: a New Folder button left of New Project... (mitcad#1649), which
  // makes the folder `path` (relative, '/') in the project at `root` with
  // this; none without it.
  std::function<ProjectFolderMade(const QString& root, const QString& path)> makeFolder;
  // Design: several designs may be chosen (Insert Component, mitcad#5090).
  bool multiple = false;
  // Place, without `root`: the project listed last, so that another one is
  // selected at first (Move to Project, mitcad#6695); "" none.
  QString lastRoot;
};

struct ProjectPickerResult {
  bool other = false; // the secondary button: the caller asks with its file or folder dialog
  bool newProject = false; // the new project button: the caller makes a project (New Project)
  bool community = false;  // Browse Community…: the caller shows the Start page's Community
  QString root;       // the project chosen
  QString folder;     // Place: the folder in it (relative, "" its top)
  // Place: the new design's file; Design: the design chosen; Project: the
  // project's folder. Absolute, '/'.
  QString path;
  // Design: every design chosen, in the list's order (`path` the first);
  // one unless `multiple`. Absolute, '/'.
  QStringList paths;
};

// The picker, modal to `parent`; none when cancelled.
std::optional<ProjectPickerResult> pickInProjects(QWidget* parent, const ProjectPickerOptions& options);

// A design's name as typed (trimmed, without a trailing .mitcad); "" when
// it is no name of a file (empty, a path, "." or ".."). For the picker's
// name field.
QString designNameOf(const QString& typed);

// A folder's path relative to the project at `root` ('/'), "" for the
// project's top or a folder outside it: the picker's `folder`.
QString folderInProject(const QString& root, const QString& folder);

} // namespace mitcad
