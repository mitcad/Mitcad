<!-- SPDX-License-Identifier: MIT -->
# Export on Save (mitcad#7241)

A save of the design also writes its STEP, STL or 3MF (the model's
[Export on Save](../../core/model-api/src/reference/import-export.md#export-on-save)).
Off in a new design.

- **The command**: `manage.export_on_save` (Manage, Design, after Units…;
  "Export on Save…"), the **Export on Save** row of the Browser's Design
  Settings (a double-click, or its menu) and the menu of Design Settings.
  The row says `Export on Save: Off` or the formats, `STEP, STL`; it reads
  the `document` query's `export_on_save`. No default shortcut.
- **The window** (`app/files/ExportOnSaveDialog`): a check box for each
  format with **Options…**, which opens File › Export's own dialog for that
  format with the options alone (`exportOptions` in
  `app/files/FileDialogs.cpp`). A format ticked anew starts with the
  options its last export had. **Folder…** and **Beside the Design** set
  the place. OK is one undo step, `Export on Save`, when something the
  design keeps changed.
- **The folder** (`export_on_save::placeOf`): one inside the design's own
  folder or its project goes into the design, relative; any other goes into
  this computer's settings alone (`exportOnSave/<the design's key>/folder`)
  and the design says `computer`. A design in a MitCad Cloud working copy
  always needs a folder of this computer; the last one used is offered.
- **After a save**: `MainWindow::writeFile` calls `exportAfterSave` once the
  design's file is written, so an autosave and the recovery copy never do.
  It asks `Document::exports_on_save` first, so a design with nothing ticked
  does no more. `ExportOnSaveWriter` takes a copy of the document with shapes
  of its own on the UI thread and writes on a `ModelWorker` of its own. A
  save during a run waits as the one pending; a later save takes its place.
- **What is known of the files**: the settings keep each file's path,
  SHA-256 and signature. A file with the same signature is not written
  again; one with another SHA-256, or none known, is somebody else's and
  stays until **Replace**.
- **The status bar** (`tellExportOnSave`): a hint `Exported Bracket.step,
  Bracket.stl.`; a warning with **Details** and **Folder…** when a file could
  not be written; a warning with **Replace** and **Folder…** for a file that
  is not this design's. Details has **Folder…** beside OK, because a button
  of the message takes the message away. Replace is kept for that design and
  file. Folder…
  opens the window, and its OK writes at once when the design has no unsaved
  changes. The next save takes the message away.
- **Closing** (`finishExportOnSave`): waits with a progress dialog and
  **Skip**; what went wrong is said in a sheet. A session that ends does not
  wait. Skip leaves the older file.
- **Save As** (`export_on_save::forget`): the setting is in the copy; the
  folder of this computer and the files known at the new name are forgotten.
- **Edit in Place**: Save Source writes the source design alone, because the
  document there also has the assembly around it. The design's own next save
  writes its files.
- **Agents**: a save through MCP writes them only with `document_save`'s
  `export_on_save` (`exportSavedForAgent`), each path checked as
  `model_export`'s.
- **Logged**: `Export on Save: STEP, STL` (the setting), then for each file
  `Export on Save: step written: <file>`, `… unchanged: …`, `… foreign: …`,
  `… stopped: …` or `Export on Save: stl failed (folder_missing): <file>`,
  with `Export on Save detail: …` when the system gave a reason; at closing
  `Export on Save: closing waits for the files` and `Export on Save: skipped
  at closing`.
- **A slow export in a test**: `MITCAD_TEST_JOB_SLEEP_MS="export on
  save=<ms>"`.
- **Tests**: `app.unit` `exportOnSaveTests`
  (`app/tests/export_on_save.cpp`), `app.export_on_save_writer` (the slow
  export and two quick saves), `cli.export_on_save` (the same files as
  File › Export's), the model's `export_on_save_7241_tests.rs`, and
  ui-export-on-save (Linux), app.ui-windows-export-on-save and
  app.ui-macos-export-on-save, which share `tools/ui-scripts/export-on-save.mitcad-ui`
  and `export-on-save-closing.mitcad-ui`.
