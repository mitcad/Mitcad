<!-- SPDX-License-Identifier: MIT -->
# Snap Fit (mitcad#6982)

The Snap Fit type of Plastic Feature (`solid.plastic`,
[COMMANDS-2.md](../COMMANDS-2.md#notes-on-particular-commands); the model's
[`snap_fit`](../../core/model-api/src/reference/holes-machine-elements.md#snap_fit)).
Its inputs are in `app/commands/SnapFitInputs.cpp`, its figures in
`SnapFitFigure.cpp`; `PlasticCommands.cpp` puts them in the panel.

- **Figure**: the row under Type shows the arm from the side and the front
  with Length, Thickness, Width, Catch Depth and Catch Length; under the
  window's fields a second one shows the clearance, and the window's length
  and depth for reference (`COMMANDS.md`, "Figures in panels").
- **Faces** (`snap_faces`) keeps a point for each click beside the row's
  faces (state object `snap_points`); the last one is Point X, Y and Z's. A
  click within 10 pixels of a point takes it out. OK makes a `snap_fit` for
  each point (`Built::more`), one undo step, all with the same sizes and
  alignment; two or more are marked in the view. In an edit a click moves
  the one point. A vertex or a construction point moves the last point to
  the place of the face nearest to it; faces of another body than the first
  point's are refused in words.
- **The handle**: a plane handle (`slide_u`, `slide_v`, inputs without a
  row) on the last point, in the face's plane there; let go, the point goes
  onto the face, no farther than its edge.
- **Catch Toward**: the axis directions and Square to a Face with **Square
  To** and **Flip**. Until the user chooses, the first point of a new snap
  fit aligns it: square to the nearest wall across an edge of its face,
  where the face or that wall is not square to an axis (or the arm grows
  along X), else +X.
- **Other Side** writes `other_side`. A `direction` of its own, which no
  row shows, is kept and written back; `fit_foot` is written for a face
  that is not flat, for Other Side and with such a direction, so that an
  older snap fit on a curved wall gets its foot when it is edited.
- **Edited**: `load` gives the point's face its component's occurrence
  (`CommandContext::bodyOccurrence`), as the session gives it to the row's
  items, or the point would not be the row's face's; `rolledBack` reads the
  face again where the feature finds it, for a body that a later feature
  used up. Point X, Y and Z left as they were loaded keep the saved
  coordinates, which have more digits than the fields show (mitcad#8162).
- **Mating Body** and **Mating Face** (shown with a mating body), **Window**
  and **Clearance**: every snap fit of the panel gets the window. The body
  must be of the snap fits' component.
- **Logged**: `Snap Fit catch toward face F1:side2 of F1.b0`, `Snap Fit
  point 2 at 110, 20, 4, 2 in all`, `Snap Fit point taken out, 1 in all`,
  `Snap Fit point 1 dragged to 112.3, 14.1, 4`, `Snap Fit point 1 on point
  F5 at 130, 20, 4, 1 in all`.
- **Test**: `tools/ui-snap-fit-test.sh` (Linux, Floating and Docked).
