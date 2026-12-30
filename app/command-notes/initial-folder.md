<!-- SPDX-License-Identifier: MIT -->
# Follow the initial folder (mitcad#7912)

**Preferences › Files and Saving › Saving › Follow the initial folder**
(`followInitialFolder`, `GeneralSettings::followInitialFolder`, the setting
`documents/followInitialFolder`, off by default). While it is on, these start
in the folder the design was first saved in:

- Save As on this computer: the path in its dialog, and **Browse…** (also
  **Another Folder…** of the project picker);
- **File › Export…** and Export… of a body, a component or a sketch;
- the kinds of file Export hands over to, also from their own commands:
  Export Snapshot, Export Turntable, Export Timeline as Script, and a
  drawing's or cut sheet's PDF, SVG, DXF, DWG and DXF with Model and Layouts.

Only the suggested folder differs; the name, the type and what the user
chooses do not. The last folders of the dialogs' groups
([File dialogs' folders](../COMMANDS-2.md#file-dialogs-folders)) are
remembered as ever and used by every other dialog. Off, and where there is no
first folder to use, the groups' rules hold: a design without a file, one in a
MitCad Cloud working copy (whose folder the user does not see), and a first
folder that is gone.

## What is kept

`framework/InitialFolder` keeps the folder in this computer's settings,
`initialFolders/<key>`, by the design's file (`designSettingsKey`). It is never
in the design, not synced and not in an exported settings file. It is kept
whether the preference is on or not; Restore Defaults turns the preference off
and leaves the kept folders.

- The first save that wrote the file is the origin (`MainWindow::writeFile` →
  `keepInitialFolder`); a canceled or failed one never gets there. An agent's
  save counts too.
- Save As takes the origin along to the new file and leaves the first file's
  own. A design without a record has the folder its file is in, before Save As
  too.
- A first save in a working copy keeps nothing; the first one in a local
  folder after it is the origin.
- A design moved or renamed in the Projects panel takes its record along
  (`moveInProject`). Moved outside MitCad, it has none: the folder it is in.
- A file written by Save Copy As, Duplicate Design, Save Component as Design or
  Save as Single Body is a design of its own: what was kept for its name goes.

## Log and tests

`Dialog folder open: <folder> (the design's initial folder)` (`export`) in
place of the group's line, and `Preferences: follow the initial folder on`
(`off`). Tests: `app.unit` (`tests/dialog_folders.cpp`) for what is kept,
`tools/ui-initial-folder-test.sh` for the dialogs and a restart, and
`tools/ui-preferences-restore-test.sh` for Restore Defaults.
