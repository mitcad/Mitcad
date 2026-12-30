<!-- SPDX-License-Identifier: MIT -->
# Own geometry before the axis it lies on (mitcad#7716)

Where a sketch's curve or point, or a body's edge or vertex, lies on an
axis (the origin's X, Y or Z, or a construction axis), the hover and a
click take the design's own item, not the axis, at every zoom and from
every direction, construction curves too. Before, both had the same pick
width and depth, so OCCT's order between them fell to rounding: a line on
an origin axis was picked at one zoom and the axis at another, and a
construction curve, whose priority is one lower, lost each tie.

- **Where:** `EdgeFirstSelector::ownBeforeAxes` (`app/PickContext.cpp`,
  `setPickAxes`), after `hiddenBehindSurface` and before the other rules,
  and once more after `transparentPartsFirst` for a transparent body's
  edges and vertices. A rule that puts something before an own curve (a
  body's face in Measure, a region in Revolve's Profiles) therefore still
  does.
- **The same place:** the own item's picked point lies on the axis's line,
  and is as near the pointer as the axis, both within under a pixel
  (`kSameOffset`). It is told from the points, not from the depths alone, so
  a view along the axis is no special case. A line in front of or behind
  the axis keeps its order by depth, and past a line's end the axis is
  picked. A point or vertex on the axis is found within its usual pick
  width.
- **Planes in front:** the own item also goes before the origin and
  construction planes right in front of it, which are see-through. An
  origin plane stands in front of an axis from most directions: in the
  default view XZ covers the first 80 pixels of the Y axis, and from the top
  XZ and YZ stand edge-on over X and Y. They took a click on a line seen
  through them. A face, a region or another edge between the plane and the
  own item stops this, so an edge hidden by its own body stays behind.
  Beside the line the plane is picked as before. A curve that lies on no
  axis keeps its order by depth against a plane.
- **Not moved:** an edge that another body hides, and an item in another
  layer (a drawn joint's frame, shown over the bodies).
- **The axis stays reachable** beside the own item, in the pick list and by
  its Browser row; an input that takes only axes has no own item to put
  before it.
- **In sketch mode** the edited sketch's items come first as before
  (`editedSketchFirst`, `SketchController::entityAt`).
- **Logs:** `MITCAD_LOG_HOVER=1` logs what the hover highlights
  (`View hover: sketch curve c8 of F3`, `View hover: nothing`); the rule is
  a step of `MITCAD_LOG_PICK_ORDER` (`ownBeforeAxes`).
- **Test:** `tools/ui-line-on-origin-axis-test.sh`.
