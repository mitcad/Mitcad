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
  **Tangent Far**. Near and Far are enabled once the other pick is clicked or
  kept on the same view (`reattachOther`). The choice asks `drawing_pick`
  with `tangent` and the other pick's `from` and `from_edge`
  (`addReattachFrom`; of a pick kept with Enter, where its view shows it) and
  is taken as a click is (`takeReattachPick`).
- **Elsewhere on the view its picks are on,** with Auto, Linear or Aligned:
  **Parallel to Edge**, **Perpendicular to Edge**. Re-attach places nothing,
  so the menu is offered while either pick is asked, not after both. The
  choice (`chooseReattachDirection`) sets Re-attach's Type, which the panel
  shows, keeps the picks made, asks the rest and then the edge that sets the
  direction, last whichever pick was asked first (`nextReattachPick`). The
  panel's Type still starts the picks again.
- **Marks** (`showReattachMarks`): each pick clicked or kept, and the edge
  that sets the direction, stays marked as the tool's picks are, until
  Re-attach writes them or is canceled. The pick asked keeps its place,
  color and width and is dashed, a corner or a center a ring
  (`DrawingSheetView::setPickMarks`, an item's `asked`), so that the two are
  told apart. This holds for every annotation with Re-attach.
- **Logged:** `Drawing Re-attach tool menu over <words>`, `Drawing Re-attach
  tool menu while pick 2 is asked`, `Drawing Re-attach tool menu: Center |
  Tangent Near (disabled) | …`, `Drawing Re-attach tool menu chose far:
  <words>`, `Drawing Re-attach tool menu chose perpendicular_to_edge`,
  `Drawing Re-attach panel Type: Perpendicular to Edge`, `Drawing Re-attach
  marks: made 1, 2, asked 3` (`none` for neither) and `Drawing Re-attach
  marks: gone`.
- **Tests:** ui-drawing-reattach-menus (Linux, Floating and Docked,
  `tools/ui-scripts/drawing-reattach-menus.mitcad-ui`); the unit test of
  `app/tests/drawing_sheet_view.cpp` for the dashed and the solid mark.
