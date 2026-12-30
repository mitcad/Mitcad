<!-- SPDX-License-Identifier: MIT -->
# A dimension's Inspection outline (mitcad#7749)

A rounded outline around a drawing dimension's value, its tolerance and its
own texts; the model's side:
[An outline around a dimension's value](../../core/model-api/src/reference/drawing-annotations.md#an-outline-around-a-dimensions-value).
It is apart from the inspection balloons and their table, which number
annotations.

- **One dimension**: the check box **Inspection outline**
  (`drawingAnnotationInspectionOutline`) under *Tolerance* in the panel of a
  linear, angle, radius, diameter or ordinate dimension, of a view or of
  what is drawn on the sheet (`DrawingWorkspace::fillAnnotationPanel`), off
  by default. It sends `edit_drawing_annotation` with `inspection_outline`
  (`annotationEdit`), one undo step.
- **Several**: the row `inspection_outline` of `selectionRows`, after
  Tolerance (`drawingSelectionInspectionOutline`,
  `DrawingWorkspace::fillSelectionRows`), for dimensions of any types, an
  angle among lengths too. Partly checked where they differ; a click then
  gives every one an outline, one undo step.
- **Logged**: `Drawing panel Inspection outline: on|off`, and `Inspection
  outline on|off|mixed` in `Drawing panel selection rows: …`.
- **Tests**: the Linux UI test `ui-drawing-selection-rows`
  (`tools/ui-scripts/drawing-selection-rows.mitcad-ui`): a saved design
  with one outlined dimension opened, the shared row and the single box set,
  undone and redone, Docked and Floating.
