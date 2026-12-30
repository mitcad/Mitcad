<!-- SPDX-License-Identifier: MIT -->
# Drawing Re-attach: the Dimension tool's right-click menus, its picks kept marked (mitcad#6962)

GitHub mitcad/Mitcad#1964, after [Drawing Dimension and
Re-attach](../COMMANDS.md#drawing-dimension-and-re-attach-tangent-near-and-far-in-type-d-middle-click-right-click-direction-mitcad5674)
and [Re-attach for every annotation on a
view](../COMMANDS.md#re-attach-for-every-annotation-on-a-view-mitcad4574).
Re-attach of a dimension offers by a right click what the Dimension tool
offers, and every pick made stays marked until it ends.

- **One menu code** (`app/drawings/DrawingTangentMenu.cpp`):
  `openTangentMenu` and `openDirectionMenu` answer for the tool and for
  Re-attach, `showToolMenu` shows either's entries, a separator and
  **Cancel** (`escape`: the tool's Esc, or `endReattach`), and
  `toolMenuStands` drops a choice when what was asked has changed.
- **When** (`reattachAsksMeasured`): while Re-attach asks one of the picks a
  distance is measured between, with the Type Auto, Linear, Aligned,
  Parallel to Edge, Perpendicular to Edge, Tangent Near or Tangent Far. Not
  for the edge that sets the direction, nor for an angle, a radius, a
  diameter or another annotation: the right click there is Re-attach's Esc.
- **Over a circle, an arc or a round face:** **Center**, **Tangent Near**,
  **Tangent Far**. Near and Far are disabled only over the round the other
  pick is already (`reattachOther`). The choice asks `drawing_pick`
  with `tangent` and the other pick's `from`, `from_edge`
  (`addReattachFrom`; of a pick kept with Enter, where its view shows it) and
  `other`, and is taken as a click is (`takeReattachPick`). As the first
  pick, and beside another round, the pick keeps its side
  ([drawing-tangent-sides.md](drawing-tangent-sides.md), mitcad#7829).
- **Elsewhere on the view its picks are on,** with Auto, Linear or Aligned:
  **Parallel to Edge**, **Perpendicular to Edge**. Re-attach places nothing,
  so the menu is offered while either pick is asked, not after both. The
  choice (`chooseReattachDirection`) sets Re-attach's Type, which the panel
  shows, keeps the picks made, asks the rest and then the edge that sets the
  direction, last whichever pick was asked first (`nextReattachPick`). The
  panel's Type still starts the picks again.
- **Marks** (`showReattachMarks`; mitcad#7753), the colors of the tool's
  hover and picks, for every annotation with Re-attach:
  - **Not confirmed yet: violet**, the Hover role. From the start every
    original edge, circle, arc and point its view still shows
    (`findReattachPending`, `pickMarks`), also with the pointer elsewhere;
    a lost one has no mark. The pick asked, which a click replaces and Enter
    keeps, is wider (`DrawingSheetView::kAskedMarkMargin`, an item's `asked`
    beside `pending`).
  - **Clicked or kept: orange**, the Handle role, painted over the violet
    and the hover. A click on other geometry takes the original's mark off.
  - **The edge that sets the direction** is the third pick with Parallel to
    Edge and Perpendicular to Edge. With Auto, Linear, Tangent Near and
    Tangent Far a dimension's own stays violet to the end, as it is kept
    without being asked (`reattachKeepsReference`); the other Types drop it.
  - **They go** when Re-attach writes or is canceled. Another Type marks the
    originals again; the first pick on another view leaves its own mark
    alone. When the model refuses the picks, the last one is asked again,
    violet. The sheet drawn again meanwhile (`refreshReattach`: an undo, an
    agent's command) moves them to where the geometry is; with the
    annotation gone, on another sheet or changed, Re-attach ends.
- **Logged:** `Drawing Re-attach tool menu over <words>`, `Drawing Re-attach
  tool menu while pick 2 is asked`, `Drawing Re-attach tool menu: Center |
  Tangent Near | …`, `Drawing Re-attach tool menu chose far:
  <words>`, `Drawing Re-attach tool menu chose perpendicular_to_edge`,
  `Drawing Re-attach panel Type: Perpendicular to Edge`, `Drawing Re-attach
  marks: made 1, 2, asked 3` (`none` for neither), `Drawing Re-attach marks
  waiting: 2, direction` (the other originals still violet) and `Drawing
  Re-attach marks: gone`.
- **Tests:** ui-drawing-reattach-menus (Linux, Floating and Docked,
  `tools/ui-scripts/drawing-reattach-menus.mitcad-ui`); the unit test of
  `app/tests/drawing_sheet_view.cpp` for the marks' colors, widths and order;
  ui-drawing-reattach-marks (Linux, Floating and Docked,
  `tools/ui-scripts/drawing-reattach-marks.mitcad-ui`) for the marks through
  a note, a dimension, a balloon and a dimension of three references.
