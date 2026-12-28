<!-- SPDX-License-Identifier: MIT -->
# Drafting on a sheet: ending a command, selecting and snapping (mitcad#7453)

What the drafting commands, Add Symbol first, do on a drawing's sheet
besides what they do on the Model tab. The sheet
(`app/drawings/DrawingSheetView.cpp`) hands its events over through
`DrawingSheetView::DraftHooks`, set in
`app/drawings/DrawingWorkspaceDraft.cpp`.

## Ending a command

- **Esc** with the sheet having the keys (`DrawingWorkspace::escape`)
  cancels a drafting command that runs before the sheet's tool, picks and
  selection; what it has done stays, one undo step. Export as Symbol's base
  pick, the inside of a model space view and Plot to Sheet go first, as
  before.
- **A right click** while a drafting command runs is the same Esc, without
  a menu, as while a sheet tool picks. A right drag is not a click.
- **Enter** goes to the command line's field, which answers as if it had
  the keys: it ends Add Symbol, gives a selection, takes a default.

## Selecting with no command running

`app/drawings/DrawingWorkspaceSheetSelect.cpp`. The sheet's lines, arcs,
circles and texts are items of the sheet, selected as annotations are. The
other entities of its paper space (a symbol or another block reference, a
polyline, a hatch, a dimension of the drafting) are found by
`drafting_pick` with `beside_items`, after the sheet's annotations and
handles and before its views:

- **Hover**: the entity under the pointer in the hover color, the view it
  lies on not outlined.
- **Click**: selects it by the click rule of
  [selection and grips](../COMMANDS.md#2d-drafting-selection-and-grips-mitcad4739);
  Ctrl takes effect at the press, Shift at the release, so that a Shift
  drag moves freely. The selection is the model's (`drafting_select`); the
  sheet's own selection and it exclude each other. Esc or a click beside
  them clears it.
- **Drag**: the Move command on the selection, from the pressed entity's
  insertion point (else its grip nearest the press); that point snaps, not
  onto where the moved entities were. One undo step, and the entities stay
  selected. Esc during the drag cancels the command.
- **Grips**: a press on one starts Grip Edit there; a drag from it is one
  stretch, a click leaves the command asking for its point.
- **Panel**: the Properties section of the selection (`drafting_properties`
  with `sheet` and `selected`), as on the Model tab but without its type
  filter.
- **Delete** and the context menu's *Delete* run Erase on it; the menu also
  has Export as Symbol… and Update from Library.
- A box on the blank sheet still selects the sheet's own items only.

None of it while a tool, the title block editor, a drawing sketch, Re-attach
or the inside of a model space view has the sheet's clicks.

## Snapping a command's point

`draftSnapQuery` asks `drafting_snap` with `sheet_snaps`
([the API reference](../../core/model-api/src/reference/drafting.md#drafting_snap))
for every drafting command on a sheet: the ends, straight edges' middles,
centers and quadrants the views show, marked and named as the drafting's own
snaps, then the sheet's grid while the drawing's Snap to Grid is on. Shift
or Alt (`DrawingSheetView::dragsFreely`) sends `free`. The commands the
application runs itself (Plot to Sheet, Linked Leader and the like) and
Export as Symbol's base point snap as before. The views' points are worked
out ahead in a job once for each command (`prepareDraftSnaps`, as for Line),
which gives way to the snaps.

## Logs and tests

`Drafting hover on the sheet: INSERT <handle>` (or `none`), `Drafting
selection shown on the sheet: <n> selected, <g> grips, <d> drawn`, `Drafting
drag on the sheet from <x>,<y>`, `Drawing Esc: ends <command>`, `Drawing
right-click: Esc of the drafting command`.

Tests: `core/model-tests/drawing-views/src/drafting_sheet_snaps_7453_tests.rs`;
`tools/ui-symbols-sheet-7453-test.sh`, `app.ui-windows-symbols-sheet-7453`
and `app.ui-macos-symbols-sheet-7453`, all three the shared steps
`tools/ui-scripts/symbols-sheet-7453.mitcad-ui`.
