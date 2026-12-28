<!-- SPDX-License-Identifier: MIT -->
# Move drawing views to another sheet (mitcad#6961)

The model's command is
[`move_drawing_views`](../../core/model-api/src/reference/drawing-views.md#views-moved-to-another-sheet);
the app sends it from `DrawingWorkspace::moveViewsToSheet`, which finishes an
open drawing sketch first. The sheet shown stays.

- **Drag in the Drawings card** (`DrawingsPanel::pressed`, `moved`,
  `released`): a view's row dragged from the system's drag distance on. The
  target is another sheet of the same drawing, its row or any row under it;
  the sheet's row has the accent outline while it takes the views, and the
  pointer says so. Esc, or letting go elsewhere, moves nothing. The list
  scrolls while the pointer is held at its top or bottom. The rows are not
  the system's drag and drop: the list keeps the mouse.
- **Several rows**: Ctrl+click and Shift+click add rows, those of the sheet
  shown selected on it too (mitcad#7451, `../COMMANDS-3.md`, *A sheet's
  contents in the Drawings card*); a drag or the menu's move from one of
  them is for all the selected views of that drawing, not for the
  annotations and sheet items among them. A plain click on one of them chooses it
  alone.
- **Move to Sheet2** and **Move to Sheet ▸** (`addMoveToSheet`,
  `app/drawings/MoveToSheet.cpp`) in the row's menu after Hide, and in the
  sheet's menu of a view after Hide View, also of a linked view and of
  several selected views. With one other sheet it is an entry of the menu
  itself, with that sheet's name (mitcad#7262: no submenu of one entry);
  with two or more, the submenu Move to Sheet lists the drawing's sheets but
  the one the views are on. With no other sheet there is no entry.
- **The status** says how many views moved and how many leaders and offsets to
  views left behind were removed. Delete View and Delete Sheet say how many
  views on other sheets went with them.
- **A parent on another sheet**: the view's row stands under its own sheet,
  its tooltip naming the parent's sheet. The parent's sheet draws the line,
  circle or arrow and takes the drags of its letters, corners and circle
  (`SheetView::callout`, the query's `callouts`); a click on the letter
  selects the view and shows its panel. **Placement** offers Revolved only on
  the parent's sheet. A view out of date from a base view on another sheet has
  the card's triangle, and **Select Base View** shows that sheet.
- **The Sheet's scale** ([sheet-scale.md](sheet-scale.md)): a view at it takes
  the scale of the sheet it goes to, and the views made from it, on whichever
  sheets, follow (`align_followers`, `core/model-api/src/drawings.rs`).
- **Logged**: `Drawings card dragging Base View 1`, `Drawings card drag over
  Drawing1/Sheet2`, `Drawings card drop: Base View 1 to Drawing1/Sheet2` (or
  `nowhere`), `Move to Sheet: Sheet2 | Sheet3` (the sheets offered, also when
  it is one), `Drawing views 2, 3 moved to
  sheet 2, 0 links removed`.
- **Test**: ui-drawing-view-to-sheet (Linux, Docked and Floating): the plain
  entry on two sheets, the submenu on three; app.unit `moveToSheetTests`.
