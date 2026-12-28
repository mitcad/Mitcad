<!-- SPDX-License-Identifier: MIT -->
# Edit Form: boxes, loops, Slide Edge and Tab (mitcad#7440)

Additions to Edit Form ([Form](../COMMANDS-3.md#form-mitcad1757),
[Transform](../COMMANDS.md#edit-form-transform-mitcad5529)). Clicks, the
vertex drag, the handles and the other edits are as they were.

## Boxes

- A left drag that starts beside the cage's elements of the kind picked
  (**Select**, or the edit's own kind) picks with a box: from left to right
  the elements that lie in it whole, from right to left also those it
  touches (a face the box lies inside too). The outline is the view's own
  (`WindowBoxLook`: solid or dashed, the Selection color).
- What can be caught is what a click could pick: vertices and edges on a
  face that looks towards the viewer, such faces themselves, everything of
  an open cage (`FormCageOverlay::vertexSeen`, `edgeSeen`, `facesViewer`).
- Alone the box replaces the picks; an empty one clears them. Shift or Ctrl
  (Cmd on macOS) held at the press adds each element caught or takes it out.
- Insert Edge Loop, Delete Edge Loop and Fill Hole take one edge
  (`forms::takesOneEdge`): a box that would leave several picked changes
  nothing and the status bar says so. While Symmetry is chosen there is no
  cage pick, and the drag is the view's.
- The drag is a `PlaneDrag` of the view (`OcctViewer::setPlaneDrag`), as
  Place Component's block of cells: a press the navigation, the orientation
  cube, a handle or a panel takes stays theirs, the view picks no body under
  it, Esc ends it without a pick, and a click beside the cage goes to the
  view as before. `PlaneDrag::selectionKeys` is new: the owner is asked for
  presses with Shift or Ctrl too.

## Loops and strips

- **An edge double-clicked** picks its loop (`forms::edgeLoop`): on both
  ways through each vertex of four edges, along the edge across from the one
  it came by, as Delete Edge Loop goes. It ends at the boundary, at a pole,
  beside a face that is no quad and where it would meet itself. An edge of
  an opening goes on along the opening past each vertex of three edges. With
  Shift or Ctrl a loop not whole yet is added and a whole one taken out.
- **A face double-clicked with Shift or Ctrl** while the one other picked
  face lies beside it picks the strip through both (`forms::faceStrip`),
  across the opposite edge of each quad, both ways.
- The gesture works on the picks before its first click
  (`FormCageOverlay::m_beforeClick`), so the first click's own pick or
  toggle does not count twice; the second press's moves and release do not
  reach the view. The first click puts the edit's handle under the pointer:
  the filter `SecondPress`, set by that click, takes the double-click before
  the handles see it.
- The edits that take one edge pick just the edge.

## Slide Edge

- **Edit › Slide Edge** (`slide`) takes one edge, or a chain or loop of
  edges. **Slide** (`slide`, 0) is the part of the way to the next edges,
  -0.99 to 0.99; its arrow stands at the first picked edge and points to the
  side of positive values, the left of that edge seen from outside, as long
  as the way there at 1 (`forms::slideWay`).
- Apply sends `form.slide`
  ([the API reference](../../core/model-api/src/reference/sweeps-surfaces.md#form-an-edge-or-loop-slid-over-the-faces-beside-it)):
  one undo step `Slide Edge in Form1`, the preview the same command with
  `preview`. A slide without one clear way (picks that branch, do not meet or
  have no single edge to follow) is refused by the model in words.
- That refusal and a **Slide** outside its range are errors (mitcad#7574):
  the panel shows the reason in its error box as soon as the preview meets it,
  and Apply is off (`Inspection::error`). The box goes when the picks or the
  value are put right, and when Undo Last Edit gives a cage the slide suits
  (`FormEditHooks::inspectAgain`). A pick still missing ("Pick an edge or an
  edge loop of the cage to slide.") stays a hint, as in the other edits.

## Tab for Display

- Tab steps **Display** between Box and Smooth while the 3D view itself has
  the keyboard (`InputDef::withTabCycleInView`, the choice's own way of
  `tabCycle`), as a choice in the panel does: kept for the next Edit Form,
  no undo step, the picks, the values and the camera as they were. A key
  held down steps once; two presses while the model computes step twice.
- In a field, a handle's value box, a menu or a dialog Tab is theirs;
  Shift+Tab and Ctrl+Tab are not read. The Display tooltip names the key.

## Logs

`Form cage box look: window, solid` (`crossing, dashed`), `Form cage box:
window of edges caught 4 (toggled) -> {…}`, `Form cage box: cancelled`,
`Form cage double-click: edges 15,16 -> 8 picked`, `Form edit Slide Edge in
Form1: done: {"by":0.25,…}`, `Panel Edit Form error: Form1: the picked edges
do not meet: …`, `Panel Edit Form message: error gone: …`, `Edit Form: Tab
steps Display`. `Edit Form: the view's click picked 0 item(s), taken by no
input` (`window`) is a pick that reached the view: a click beside the cage,
never one, a double-click or a box over it.

## Tests

`app/tests/form_cage.cpp` (`loopTests`, `boxTests`, `slideTests`), the
model's `core/subdiv/src/slide.rs` and `a_loop_slides_as_one_step`
(`core/model-tests/api/src/form_tests.rs`), and the UI test
`tools/ui-form-pick-slide-test.sh` with its twins
`tools/ui-windows-form-pick-slide-test.ps1` and
`tools/ui-macos-form-pick-slide-test.sh`, Floating and Docked.
