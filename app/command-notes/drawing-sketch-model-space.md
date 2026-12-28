<!-- SPDX-License-Identifier: MIT -->
# Drawing sketches on a model space view (mitcad#6831)

A sketch on a model space view works on the 2D drafting it shows as a sketch
on a design view works on the view's edges
([the model's part](../../core/model-api/src/reference/drawing-annotations.md#drawing-sketches-on-a-model-space-view);
[drawing sketches](../COMMANDS.md#drawing-sketches-under-a-view-mitcad5811)):

- **Drawing Sketch** projects the drafted lines, arcs, circles and polyline
  segments the view shows, those of its block references too, as linked
  reference curves. The sketch's lines snap to them, and constraints and
  dimensions take them, as they take a projected edge.
- **Project** (`sketch.project`, P) takes the drafted line, arc or circle
  under the click. The `drawing_sketch` query's `model_space` tells the editor
  that the view shows the drafting; a click for the panel then asks
  `drafting_viewport_curve` instead of `drawing_pick`, and the item it makes
  (`draftedCurveItem`, `framework/Selection.hpp`) is an edge that keeps what
  the query named, which `projectInDrawing` sends as `drafted`. A text, a
  hatch, a dimension, an ellipse or a spline is not picked.
- **An edge of no body**: a command's pick is looked up on its body
  (`CommandSession::referable`), and one whose body is gone is not taken. A
  drafted curve (`isDraftedCurve`) goes past that: the model finds it in the
  drafting.
- They follow the drafting: after an edit in the model space and after a
  change of the view's window, scale or turn. One deleted there, on a layer no
  longer shown or outside the window stays where it was, and the sketch's
  warnings say so.
- **Line Type** on such a curve is refused in words: its line type is changed
  in the model space.

Logged: `Drawing sketch editor command pick: a drafted line`, `… a drafted
arc`, `… a drafted circle`.

Tests: `tools/ui-drawing-sketch-model-space-test.sh` (hidden Xvfb, the steps
`tools/ui-scripts/drawing-sketch-model-space.mitcad-ui`: a drafted line and a
circle projected, a line snapped and held to the drafted one, the drafted
line moved, Drawing Sketch on the view, the view turned and the model
panned in it, mitcad#6837), and the unit test `context_menu` (the item).
