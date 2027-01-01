<!-- SPDX-License-Identifier: MIT -->
# Parameter Table on a drawing (mitcad#8220)

In the DRAWING tab's Tables group between Inspection Table and Fiducial;
Custom Table stays the group's last. What a table lists, how it is drawn and
what the commands take is in [the API
reference](../../core/model-api/src/reference/drawing-annotations.md#parameter-tables-on-drawings).

- **`drawing.parameter_table`** (Parameter Table, `SheetPick::Point`): one
  click places the table's upper left corner, snapped as Text is; no view is
  picked. The panel has **Rows**: *User Parameters*, *Published*, *All
  Parameters* or *Chosen* (`parameterRowChoices`).
- **Published**, not Favorites: Edit Parameters names the parameters with a
  star so; the model reads `favorites` as the same rows.
- **Chosen** shows **Parameters** under Rows: the design's parameters, the
  user's first, with a check each (a click selects a row, Space or a click
  on its box checks it). The tool keeps what was checked for its next table;
  a name the design no longer has, renamed or deleted since, is left out
  at the click (`withoutGoneParameters`).
- **Its caption** under the icon is *Parameters* (`kShortLabels`).
- **The panel of a table on the sheet** (`fillParameterTableRows`): Rows and
  the same list first, then what every table has (`fillTablePanel`). A check
  is one undo step, and the list built again keeps the keyboard, its row and
  how far it was scrolled.
- **Logged:** `Drawing option rows: chosen`, `Drawing option parameters: a,
  b`, `Drawing table <id> parameters: a, b`; its rows in `Drawing annotations
  drawn: <id> = …`; the list's rows as `Drawing panel
  drawingOption_parameters row <name> at x,y` and `drawingTableParameters`.
- **Tests:** `drawing_tools`, `sheet_drawn_picks`, `ui-drawing-parameter-table`.
