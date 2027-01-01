<!-- SPDX-License-Identifier: MIT -->
# The names of new designs, and their file at once (mitcad#8218)

Two rows of **Preferences › Files and Saving › Saving**, both unset by
default: names and saving are then as they were.

## Name of a new design

`newDesignName` (`GeneralSettings::newDesignName`, the setting
`documents/newDesignName`, synced and exported) is a pattern:
`{YYYY}`, `{YY}`, `{MM}`, `{DD}`, `{HH}`, `{mm}` and `{ss}` become the local
date and time, other text stays, a typed `.mitcad` is left out
(`framework/NewDesignName`). The field does not take a character that a file's
name cannot have on every system; the note under it (`newDesignNameNote`) says
so, and also when the whole name cannot be used (a device's name, a dot at the
start, too long). Such a name is not saved, and one in an edited settings file
counts as none.

- An untitled new design has the name on its tab, in the window title, in its
  recovery copy and as what Save and Save As fill in (`MainWindow::documentName`
  through `DocumentSession::State::shownName`). It is kept apart
  (`State::proposed`) from `documentName`, the name of an import or a version
  opened as a design, so the empty untitled design is still one that an open
  replaces (`emptyUntitledDesign`).
- It is given when the design is made (`beginNewDesign`), again when the design
  that waits under the Start page is shown, and when the pattern changes while
  nothing is made in the design. New default units keep it.
- `_2`, `_3` and so on is added where the name is taken: in the folder below
  while that is on, else in the folder where Save As starts, and among the open
  designs that have no file.
- New Design in the Projects panel proposes it (`ProjectsPanel::freeName`), and
  so does the dialog that asks the name where there is no panel. Components
  keep `Component1` and so on.

## Save new designs at once in

`saveNewDesigns` with the folder `newDesignFolder` and Browse… (the settings
`documents/saveNewDesigns` and `documents/newDesignFolder`; this computer's
own: neither synced nor exported). `MainWindow::saveNewDesignAtOnce`
(`files/MainWindowNewDesign.cpp`) writes the file through `writeFile`, as Save
does; from then on it is any saved design, and its recovery copies go to the
recovery folder.

- File › New Design and the Start page's New Design without a project: at once.
- Every other new design without a file, as the one MitCad starts with, the
  one under the Start page, the one of Start action's New design, a tutorial's
  or an agent's: at its first change (`saveNewDesignAtFirstChange`), so no empty
  files are left. One restored from recovery stays as it was.
- Not a design whose first save offers a project (`m_newWorkPlace`,
  `m_projectDir`).
- It is tried once for each design. Without a folder, or with one that is gone
  or cannot be written, the design stays untitled and a warning says why.

## Log and tests

`New design named <name>`, `New design saved at once: <file>`, `New design not
saved at once: <why>`, `Preferences: name of a new design <pattern>` (`none`)
and `Preferences: save new designs at once on, in <folder>`.
`MITCAD_TEST_NEW_DESIGN_TIME` gives the tests a fixed time. Tests: `app.unit`
(`tests/new_design_name.cpp`), `tools/ui-new-design-names-test.sh` (both rows,
the first change, Save As, a kill and the recovery) and
`tools/ui-projects-naming-test.sh` (the panel's proposal).
