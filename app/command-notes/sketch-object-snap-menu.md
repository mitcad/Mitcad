<!-- SPDX-License-Identifier: MIT -->
# The Object snap menu at a sketch's point prompts (mitcad#8194)

**Shift + right-click** where a 2D or a 3D sketch asks for a point opens the
Object snap menu of 2D drafting ([object-snap-menu.md](object-snap-menu.md)):
the same entries and labels (`fillDraftSnapMenu`), in the Design workspace.
`app/MainWindowSketchSnapMenu.cpp` shows it, `app/sketch/SnapChoices.hpp` has
what it sets, `SketchSnapChoices.cpp` and `Sketch3dSnapChoices.cpp` apply it.

## Opening it

- The view keeps the press, unlike the sheet: Shift + right-drag pans in Right
  Orbit and the trackpad navigations (`navigationBindings`). A still click asks
  for the view's context menu as ever, and `MainWindow::showContextMenu` opens
  this one instead when the press had Shift and neither Ctrl nor Alt
  (`OcctViewer::contextMenuKeys`) and a point is asked (`snapPrompt`).
- A point is asked by a drawing tool, or by a command's input that picks
  points with the sketch's snaps (Move/Copy's Point to Point). Not by a tool
  that picks geometry (Trim, Sketch Dimension, the first click of a Tangent
  Arc), while a value is edited or something is dragged, nor in a sketch of the
  Drawing workspace: there the click is the plain right click.
- The keyboard's menu key opens it in the view, and in a 2D tool's value field
  while nothing is typed there (with text, the field's own menu).
- Esc closes the menu alone; the prompt and the points picked stay.

## The checks

- Every object snap the sketch has runs at first; Extension follows the
  palette's Snap to line extensions, whose box has the last word. A choice
  holds until the edit of the sketch ends: no command of the model, no undo
  step, nothing saved. The grid and the alignment guides have their own
  switches and are no object snaps.
- What does not run is left out before the ranking (`SnapSettings::off`,
  `dropUncheckedSnaps`), so the next target near the pointer wins, for the
  marker, the preview, the click and the constraint alike. Drags of points and
  of a command's handles are no prompts and keep every snap.
- What a target is (`snapRuns`): a point of the sketch is an **Endpoint** where
  an open curve ends, a **Center**, the **Origin**, else a **Node**, and any one
  of them checked is enough; a body's vertex and a section curve's end are
  endpoints; along a curve, an axis, a body's edge, a section curve or a face
  is **Nearest**; a construction point is a node.
- **Tangent**, **Perpendicular** and **Parallel** are what the drawing tools
  infer (`SketchTool::infersSnaps`, `objectSnapRuns`). The palette's own *Auto
  constraint* section is not theirs to switch.
- A snap that the prompt never has is shown unchecked and disabled, with why in
  its tooltip: Apparent Intersection and Insertion in a 2D sketch; the
  intersections, Extension, Quadrant, Tangent, Perpendicular, Parallel and
  Insertion in a 3D one; the directions for a tool that infers none.

## The actions for the next point

- **None** drops every object snap; the guides and the grid stay.
  **Temporary Track Point** gives guides through a point picked first (level
  and plumb; in 3D along the manipulator's X, Y and Z), also with Snap to point
  alignment off; at a point of the sketch the point placed gets its Horizontal
  or Vertical. **From** places it at an offset from a base point: the
  pointer's, in the grid's steps while it snaps, or typed. **Mid Between 2
  Points** needs two picks. The last two give a `Placed` snap: exactly there,
  held by no constraint, moved by no inference.
- The first pick is a press the tool never sees. The action ends with the point
  the tool takes; a click the tool refuses keeps it; Esc, or a plain right
  click, drops it before anything of the tool. From's two or three offsets take
  the place of the tool's value fields until then. In a 2D sketch only of those
  that place its point (`FieldSpec::placesPoint`: X, a Length): Create Block's
  Name, Rotate, Sides or a Corner Radius stay behind the offsets, and what is
  typed there counts. For a command's input the actions are disabled.
- A 2D tool gets the same place with the press and with the release of a click
  (`holdPlacedPress`), though the action ends with the press; a pointer dragged
  further than `kClickPixels` in between gives its own place, such as the
  corner of a text's frame.
- What a tool asks of the click itself it asks of the `Placed` point, not of the
  pointer, which lies on the second pick: a 3D fit point spline closes when that
  point is on its first one (`Sketch3dController::place`).

## Logs and tests

As in drafting `Object snap menu opened: …`, `Object snap menu: midpoint off`,
`Object snap menu closed`, and `Object snap menu: once m2p`; `Sketch object snap
midpoint: off`, `Sketch snap for the next point: From`, `Sketch snap From: first
point at (30, -30), point p10`, `Sketch snap From: point placed`, `Sketch snap
From: dropped (Esc)`; in a 3D sketch the same after `3D sketch`.

Tests: `ui-sketch-snap-menu-8194`; the app.unit tests `objectSnapChoiceTests`
(`sketch_snap.cpp`) and `snapTests` (`sketch3d_draw.cpp`).
