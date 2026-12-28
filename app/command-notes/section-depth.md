<!-- SPDX-License-Identifier: MIT -->
# Section Depth, angled sections of more bends and lines square to an edge (mitcad#6983)

Section View (`drawing.section_view`) and a placed section view; the model's
side: [Section Depth](../../core/model-api/src/reference/drawing-views.md#section-depth)
and [The cutting line](../../core/model-api/src/reference/drawing-views.md#the-cutting-line).

- **Section Depth (mm)** on Section View's panel (`drawingOption_depth`) and
  on a placed section view's (`drawingViewDepth`): how far behind the cut the
  view shows. Empty (*No limit*) by default: everything behind it. With a
  cross-section, removed or revolved, the field is grayed and its tooltip says
  "A cross-section shows nothing behind its plane". On a placed view, what is
  no length above 0 is turned down in the status bar and the field goes back;
  an emptied field removes the depth. `add_drawing_view` and
  `edit_drawing_view` with `depth`.
- **The depth line**: with one section view with a depth selected, its parent
  shows a dashed line where the depth ends, one behind each leg, with a square
  handle in its middle (`SheetView::depthLines`, `Drag::Depth`). A drag moves
  it across itself, all the legs' lines together, dashed where they go: onto
  the parent's points and the grid as a leg's drag, with Shift or Alt where it
  is dropped. On release `edit_drawing_view` with `depth: {"leg", "to"}`. It
  is never printed or exported.
- **Angled Section** takes any number of bends: the corners are clicked in
  turn and a click on the last one again ends the line, as for an Offset
  Section (`takeSectionCorners`).
- **Along or square to a straight edge**: the next corner of the line, within 4
  degrees of the direction of the straight edge under its first click, or of
  the last one the pointer passed over, or of square to it, turns exactly onto
  it, the angle shown beside it (`snapLineAngleAlong`, as Line's second end). A
  section's end dragged turns the same way from the corner beside it. A point
  of the view wins, multiples of 45 degrees stay, and Shift or Alt places the
  corner freely. The later legs of an Offset Section turn along its first leg
  or square to it. The edge comes from `setEdgeDirectionAt` and
  `hoverEdgeDirection`. Break's sides are as they were.
- **Logged**: `Drawing option depth: 20`, `Drawing view 2 depth line 0 at x,y`
  (with the places), `Drawing view 2 depth line 0 dragged to x,y`, `Drawing
  snap: section line at 163 degrees`.
- **Tests**: `app.unit` (`app/tests/drawing_section_cut_tools.cpp`: the option,
  the commands; `app/tests/drawing_section_grid.cpp`: an edge at 73 degrees,
  an angled line of three bends, the depth line's drag); the Linux UI test
  `ui-drawing-section-drag`.
