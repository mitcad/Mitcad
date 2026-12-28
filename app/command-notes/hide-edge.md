<!-- SPDX-License-Identifier: MIT -->
# Hide an edge in a drawing view (mitcad#6952)

One edge left out of one view and brought back, on the line choices a view
keeps ([the API reference](../../core/model-api/src/reference/drawing-views.md#hide-one-edge-of-a-view)).

- **Hide Edge** in a view's menu, after Edit Line…, over a projected edge
  (`DrawingWorkspace::edgeAt`): `edit_drawing_line` with the edge's names and
  `shown` false alone (`edgesShown` in `app/drawings/DrawingTools.cpp`), one
  undo step. On one of two or more edges picked with Ctrl+click it is **Hide
  Edges (n)** and takes them all (`pickedLineEdges`); the picked edges are
  let go then.
- **Show Edge (1)…**, for two or more **Show Edges (n)…**
  (`drawingViewShowEdge`, mitcad#7127) in the view's panel, under Show All
  Lines, while the view leaves out edges one by one: a menu
  (`openHiddenEdges`) with a row for each of them, named by what it is, its
  size and its body (`hiddenEdges`: `Line 40, Body1 (Bracket:1)`, `Curve,
  Body1`), and **Show All** for two or more. The row pointed at marks its
  edge on the sheet (`drawing_pick` with `pick`); a chosen one is drawn
  again, one undo step.
- **The name.** Not *Show Hidden Edges*: the view's **Hidden Edges** check
  box draws the edges behind the part dashed, which is another thing. *Show
  Hidden* in the view's menu lists bodies and components.
- A click finds a free-form edge along the curve the view draws, also a
  closed one (a pocket's edge on a round), for Edit Line…, Hide Edge and
  Ctrl+click; its mark follows the curve.
- No click takes a left-out edge; a held press's list names it *Edge of
  Body1, not shown* (`undrawn` `left_out` in the `drawing_pick` answer,
  `pickWords`), apart from *Hidden edge of Body1*, one behind the part.
- **Logged**: `Drawing hidden edges of view <n>: <name> | <name>` when the
  list opens, `Drawing hidden edge marked: <name>`; the choices themselves in
  `Drawing lines: …`, ending with `hidden`.
- **Tests**: ui-drawing-hide-edge (Linux) and app.ui-windows-drawing-hide-edge
  on the shared steps `tools/ui-scripts/drawing-hide-edge.mitcad-ui`;
  `app/tests/drawing_tools.cpp` (the commands and the names).
