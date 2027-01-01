<!-- SPDX-License-Identifier: MIT -->
# The Object snap menu of 2D drafting (mitcad#7755)

**Shift + right-click** at a drafting command's point prompt (a point, or a
distance or an angle from the base point) opens a menu of the object snaps, on
the sheet and on the Model tab. The entries and the gesture are in
`app/drawings/DraftSnapMenu.cpp`, the workspace's part in
`app/drawings/DrawingWorkspaceSnapMenu.cpp`. The same menu at a sketch's point
prompts in the Design workspace: [sketch-object-snap-menu.md](sketch-object-snap-menu.md).

## Opening it

- `DraftSnapMenuGesture`, an event filter on the sheet and on the Model tab's
  drawing area, takes a right press with Shift (and neither Ctrl nor Alt) while
  a point is asked: the press, the release and the mouse's context menu event,
  which comes with the press on Linux and macOS and after the release on
  Windows. So the sheet's right click, the command's Esc, does not run. The
  menu opens after the release; a drag of more than 4 pixels opens none.
- With no point asked, or while a sheet's own tool or the title block editor
  has the clicks, nothing is taken: the click is the plain right click.
- The keyboard's menu key opens it at a point prompt too, with the keys on the
  sheet, on the drawing area or in the command line's field while nothing is
  typed there (with text, the field's own menu).
- Esc closes the menu; the prompt stays.

## What it does

- **The checkable entries** are the object snaps in the order of the prompt's
  snap names (`SNAP_NAMES`, `core/drafting/src/command/snap.rs`), checked as
  the snaps run: the drawing's saved running snaps, changed by what was chosen
  in the menu. A choice goes to `m_draftSnapChanges`, by the snap's name, and
  from there with every `drafting_snap` query as `running_changes`
  ([the API reference](../../core/model-api/src/reference/drafting.md#drafting_snap)).
  A kind never chosen follows the drawing's settings.
- The choices hold for the picks and commands after it and on both tabs of
  that drawing. Closing the drawing, or opening another in its place, drops
  them. They are not saved and make no undo step; `drafting_snap_settings`
  sets the saved ones.
- F3 (`object_snaps`) stays the master switch: with it off nothing runs, the
  checks stay, and checking a snap says in the status bar that they are off.
- A view's ends, middles, centers and quadrants snap on a sheet whether or not
  the kind runs, as before; a kind unchecked in the menu no longer does.
- **None**, **Temporary Track Point**, **From** and **Mid Between 2 Points**
  are for the next point only: `non`, `tt`, `from` and `m2p` typed at the
  prompt. They are disabled at a distance or an angle and for the commands the
  application runs itself (Plot to Sheet, Linked Leader), which take none.
- After the menu the snap, its hint and the preview are asked again where the
  pointer is.

## Logs and tests

`Object snap menu opened: Endpoint on, Midpoint off, …`, `Object snap menu:
midpoint on`, `Object snap menu: typed m2p`, `Object snap menu closed`.

Tests: `ui-drafting-snap-menu-7755`, on the steps
`tools/ui-scripts/drafting-snap-menu-7755.mitcad-ui`; the app.unit test
`draftSnapMenuTests` (the gesture with either order of the context menu event);
`core/model-tests/api/src/drafting_snap_4738_tests.rs` and
`core/model-tests/drawing-views/src/drafting_sheet_snaps_7453_tests.rs`
(`running_changes`).
