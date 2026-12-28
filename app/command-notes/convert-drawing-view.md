<!-- SPDX-License-Identifier: MIT -->
# Convert to Base View and Convert to Projected View (mitcad#6966)

Two entries of a drawing view's right-click menu on the sheet, before Hide
View, and of its row's in the Drawings card, before Hide or Show: the model's
[`convert_drawing_view`](../../core/model-api/src/reference/drawing-views.md#converting-views),
in `app/drawings/DrawingWorkspaceConvertView.cpp`. Each is one undo step and
keeps everything on the view.

- **Convert to Base View** (a projected view): at once. The row is then
  *Base View 2* at the sheet's own level, and its panel has a base view's
  rows.
- **Convert to Projected View…** (a base view of the model; not of a Flat
  Pattern or the model space): the sheet's hint is *Click the view it is to
  be projected from (Esc: cancel)*, the view under the pointer outlined. A
  click on a view converts the view, which moves onto that one's line. A
  click beside the views says *Click on a view.*; a refusal is the status
  bar's error in the model's words, and another view may be clicked. Esc, a
  right click, another tool, another sheet or closing the drawing ends the
  wait (`DrawingWorkspace::m_convertView`, `convertPick`, `endConvertPick`).
- From a row: the row's drawing and sheet are shown first, a title block
  being edited is kept as with Done and an open drawing sketch is finished,
  as when a tool starts.
- Which entry a view has: `viewConversion` in `app/drawings/DrawingTools.cpp`,
  by the view's `type` and what it shows (the `drawings` query's rows have
  `model_space` and `flat_pattern`).
- **Logged**: `Drawing Convert to Projected View: view 3 waits for its
  parent`, `Drawing Convert to Projected View ended: view 3`, and the
  command as `Drawing command: {…}`.
- **Tests**: ui-drawing-convert-view (Linux, Docked and Floating),
  `drawingToolsTests` in app.unit; the model's in
  `core/model-tests/drawing-views/src/convert_view_6966_tests.rs`.
