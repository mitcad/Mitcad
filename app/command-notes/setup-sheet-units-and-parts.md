<!-- SPDX-License-Identifier: MIT -->
# The setup sheet's units, parts and version (mitcad#7224)

Setup Sheet…, Setup Sheet (All Setups)… and Post Process write the page the
model makes (`cam_setup_sheet`, docs/cam.md "Setup sheet"). The unit, the
parts and the materials come from the design; nothing is asked. The
application adds one thing, the design's version:

- **`MainWindow::savedVersion()`** (`app/files/MainWindowVersions.cpp`) is the
  query's `version`: `{number, date}` of the file's newest version while the
  file is that version and the design has no unsaved changes, `{date}` of a
  file saved without a version, `{}` for a design with changes saved nowhere.
  The date is the day in the computer's time zone.
- **Post Process** asks it before it records the post in the design
  (`cam_post_record`), which counts as a change: the sheet names the version
  the program was made of.
- **Words**: the new lines are in `SHEET_LABELS`
  (`core/model-cam/src/document/cam/setup_sheet.rs`), which the application
  gets from `cam_setup_sheet_labels` and translates as the model's messages.
- **Tests**: `core/model-tests/cam/src/setup_sheet_7224_tests.rs` (the page),
  ui-cam-setup-sheet (Linux: the pages an inch design and a metric one get
  from Setup Sheet…) and `tools/ui-cam-setup-sheet-look.sh`, which prints
  the pages into pictures.
