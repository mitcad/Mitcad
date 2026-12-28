<!-- SPDX-License-Identifier: MIT -->
# Center Dimension Text and Center Text (mitcad#7441)

A linear dimension's text kept in the middle between its extension lines
while Snap to Grid puts its line on the grid; the model's side:
[Dimension text kept in the middle on the grid](../../core/model-api/src/reference/drawing-annotations.md#dimension-text-kept-in-the-middle-on-the-grid).
Snap to Grid itself: [COMMANDS.md](../COMMANDS.md#drawing-snap-to-grid-mitcad4137).

- **Center Dimension Text** (`drawingDefaultCenterDimensionText`): a check
  box under **Snap to Grid** in the sheet panel's *Drawing settings*, off by
  default; `edit_drawing` with `center_dimension_text`, one undo step, kept
  in the drawing. It acts while Snap to Grid is on
  (`DrawingWorkspace::m_centersText`: both on).
- **Placing**: the click asks `drawing_snap` and sends `"on_grid": true` as
  before (mitcad#4276); the marker and the preview's value stand on the
  line's middle.
- **Dragging** (`annotationMoved`, `selectionMoved`): a linear dimension's
  `edit_drawing_annotation` gets `"on_grid": true`, not with Shift or Alt
  held. A text dropped clearly beyond an extension line stays there.
- **Re-attach** (`finishReattach`, and **Use Proposed**, `reattachTo`): its
  edit gets `"on_grid": true`; the model leaves what is not a linear
  dimension as it is.
- **Center Text** (`drawingAnnotationCenterText`): a button in a linear
  dimension's panel, enabled while its text is off the middle
  (`textOffMiddle`), its tooltip saying why when it is not;
  `edit_drawing_annotation` with `center_text`. It works with Snap to Grid
  off too: the text alone. With several linear dimensions selected the row
  `center_text` of `selectionRows` gives the same button
  (`drawingSelectionCenterText`) for every one whose text is off the middle,
  one undo step.
- **Logged**: `Drawing panel Center Text: enabled|disabled` and `Drawing
  panel selection Center Text: enabled|disabled`.
- **Tests**: the Linux UI test `ui-drawing-center-text`
  (`tools/ui-scripts/drawing-center-text.mitcad-ui`).
