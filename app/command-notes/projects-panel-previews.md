<!-- SPDX-License-Identifier: MIT -->
# Previews in the Projects panel (mitcad#7411)

GitHub mitcad/Mitcad#2031. **Show Previews**, a checkable entry at the end
of the [Projects panel](../COMMANDS-2.md#projects-panel)'s Projects menu:
each design row shows the design's saved preview. Off by default; kept on
this computer as `projects/previews` (`ProjectsSettings::previews`), for both
layouts. Another window's panel follows when it reads its rows the next
time.

- **The picture** is the one every save writes from the 3D view
  (`recent::designPreviewPath`, by the design's path), which the Start page's
  cards show. A design moved, renamed, or never saved in MitCad on this
  computer has none until it is saved here.
- **The slot** is 72 x 48 px at Icon size 100 % (`uiIconSize`), in the place
  of the row's icon: the picture as large as fits, centered, its corners
  rounded, or without one the preset's icon in its own size, centered
  (`designRowIcon`). Every design row has the slot's height, so no row moves
  when a preview comes. The name follows the slot and is elided in the
  middle as before. Folders, projects and other files keep their rows, and
  with the option off so do the designs.
- **Reading** (`projects/DesignPreviews`): off the UI thread, one file at a
  time, for the designs listed; a picture is kept in the slot's size by its
  design's path and its file's time and size, and dropped when its design
  leaves the panel or the option is turned off. A save tells every window's
  panel (`MainWindow::saveDesignPreview`, `ProjectsPanel::previewSaved`),
  which looks at that design alone and changes that row alone: the
  selection, the folds and the place scrolled to stay. While a name is typed
  or a row dragged the pictures wait, as rows read do.
- **`NativePictureSizeRole`** on a row's name cell is the slot's size; the
  Qt delegate (`ProjectsRowDelegate`) and the AppKit outline (not built now,
  [macos-shared-qt.md](../../docs/macos-shared-qt.md)) take the picture's
  room and the row's height from it.
- **Logged**: `Projects panel: previews on` (`off`), `Projects panel:
  previews on (remembered)` at the start; the `Projects text` line of a
  design ends its marks in `, preview` or `, no preview` while the option is
  on, once its file was looked for.
- **Tests**: the unit test `design_previews` (a picture found, none, a file
  that is no picture, one saved again; the slot's icon) and
  `tools/ui-projects-previews-test.sh` with
  `tools/ui-scripts/projects-previews*.mitcad-ui` (turned on, a save that
  moves no row, off and on, a restart; Docked, also with the dock floated).
