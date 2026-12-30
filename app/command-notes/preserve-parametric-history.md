<!-- SPDX-License-Identifier: MIT -->
# Preserve geometry or Preserve parametric history (mitcad#7372)

GitHub mitcad/Mitcad#2010. File › Open and Import ask what becomes of the
features that do not rebuild as in the file.

- **Import Design** (`askImportHistory`, `app/files/ImportHistoryChoice.cpp`,
  object name `importDesign`): the radio buttons **Preserve geometry**
  (`importPreserveGeometry`, checked, with the keyboard) and **Preserve
  parametric history** (`importPreserveHistory`), each with what it means
  under it, and Import (default) and Cancel (the import does not start).
  The choice is made for each import and not remembered.
- **Which files** (`importAsksHistoryChoice`): `.f3d`, `.f3z`, `.ipt`,
  `.sldprt`, `.FCStd`, `.sc`, `.solidcraft`. An `.iam` has the same two
  rows (`addImportHistoryChoice`) in Import Assembly, enabled while
  Components with their design history is on. A `.sldasm` is not asked: its
  parts come in as their stored bodies.
- **Several files** (`DesignImportBatch::preserveHistory`,
  `MainWindowFiles.cpp`): asked once, for the first file that has the
  choice, with the number of files. An assembly imported as stored bodies
  does not decide for the files after it.
- **Not asked**: `--open` and MCP, which take **Preserve geometry**, an import
  run again (kept deviations, a file found later) and the import's own
  tries: they keep the choice made (`F3dImport::setPreserveHistory`).
- **What is sent**: `preserve_history` in the worker's options
  (`F3dImport::startImport`), for every format's command
  ([the reference](../../core/model-api/src/reference/import-export.md#preserve-parametric-history)).
- **The report**: a feature kept without a result has the outcome *failed*
  and an error on its row (`kept` for a SolidCraft design); the counts name
  them only when there are some. Keep Deviating Results? does not come:
  what builds is kept.
- **Repair**: nothing of its own. A failed feature is one as any other:
  Edit Feature, Recompute All, Undo.

Log: `Import Design dialog opened: part.f3d`, `Import Design: part.f3d:
Preserve parametric history` (`Preserve geometry`, `canceled`), `Import
Assembly: top.iam: Preserve parametric history`, `Import of part.f3d:
Preserve parametric history`, `Import report: part.f3d: 3 items (2
parametric, 0 partial, 0 fallback, 0 skipped, 1 failed), …`.

Tests: `tools/ui-preserve-history-test.sh` (both layouts: canceled,
preserved, repaired by Edit Feature, undone),
`tools/ui-scripts/import-into-design.mitcad-ui` (asked once for two files),
`cli.preserve_history`, `cli.import_iam_preserve_history`.
