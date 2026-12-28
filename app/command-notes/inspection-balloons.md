<!-- SPDX-License-Identifier: MIT -->
# Inspection balloons, fiducials and inspection tables (mitcad#6963)

Three tools of the DRAWING tab's Tables group after Balloon, and two
commands. The items and their numbers, what the table lists and the PDF's
fields are the model's
([the API reference](../../core/model-api/src/reference/drawing-annotations.md#inspection-balloons-fiducials-and-inspection-tables));
the tools' definitions are in `app/drawings/DrawingTools.cpp`, what they do
on the sheet in `app/drawings/DrawingInspection.cpp`.

- **`drawing.inspection_balloon`** (Inspection Balloon,
  `SheetPick::Annotation`): the annotations selected when it starts that
  take a balloon (`takesInspectionBalloon`) and have none get theirs in one
  `add_inspection_balloons`, in the order they were selected. Then each
  annotation clicked, on whatever sheet is shown, until Esc. A click that
  finds none is told as a hint (`NoticeLevel::Hint`) and the tool stays on;
  one on the model's annotation that a view brings in
  (`DrawingSheetView::modelItemAt`) says that Keep Model Annotations makes
  it the drawing's own first (mitcad#7123).
- **`drawing.inspection_table`** (Inspection Table, `SheetPick::Point`): one
  click places the table, snapped to what is drawn on the sheet as Custom
  Table is; the tool ends with the table selected.
- **`drawing.fiducial`** (Fiducial, `SheetPick::InspectionItem`): first the
  item (its balloon, its row in an inspection table or a fiducial clicked,
  the balloon selected alone when the tool starts, or the panel's **Item**),
  then the click where the mark goes, also on a sheet shown meanwhile
  (`chooseFiducialItem` turns the pick into `SheetPick::Point`). Esc drops
  the item first, then ends the tool. On a view the mark goes with the view.
  A click that finds no item is told as a hint.
- **`drawing.renumber_inspection`** (Renumber Inspection Balloons): also a
  button in the panel of a balloon and of a table, and an entry of their
  right-click menus. Off while the drawing has no inspection items.
- **`drawing.fillable_fields`** (Fillable Inspection Fields): checked while
  on, on at every start; also in the drawing bar's Export… menu. Off,
  `export_drawing` gets `"fillable_fields": false`. Export Drawing has the
  check **Fillable inspection fields** of its own.
- **Captions** under the icons (`kShortLabels`, mitcad#7123): *Inspection*
  for Inspection Balloon and *Table* for Inspection Table, a word of each
  name, which are wider than the room; *Balloon* is the Bill of Materials'
  balloon's. The panels, menus, tooltips and the command search have the
  names.
- **The panels:** a balloon's has its item's **Name**; a table's, over the
  rows every table has, **More Columns** (the names of its own columns with
  commas between them) and **Final Sign-off Row**. The title of a balloon's
  and a fiducial's panel gives the item's number.
- **Cells typed in place:** a double-click on one of the entry's
  `typed_cells` opens the custom tables' cell editor over it; the text goes
  to the item's balloon (`inspection.cells`), so it stays in its row
  however the table is sorted. The other cells take no text: they are worked
  out, or filled in by the inspector.
- **Moved together:** in a selection that moves, a balloon whose annotation
  moves too and a fiducial whose view moves are not moved a second time.
- **Logged:** `Drawing model item <name> at x,y` (a place on each of the
  model's annotations the sheet's views bring in), `Drawing fiducial item:
  2` (or `none`), `Drawing inspection balloons renumbered: 3, removed 1`,
  `Drawing Fillable Inspection Fields: on|off`, `Drawing inspection
  table <id> row of item <n> at x,y`, `Drawing inspection table <id> item
  <n> <column> at x,y`, `… edited in place`, `… typed: <text>`.
- **Tests:** `ribbonLabelFitTests` (the captions), ui-drawing-inspection
  (Linux).
