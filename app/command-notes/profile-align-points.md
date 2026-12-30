<!-- SPDX-License-Identifier: MIT -->
# Profile: Align picked in the view (mitcad#7752)

Profile's *Along sketch lines* (`build.profile`, `BuildCommands.cpp`) shows a
point at each place of the section that **Align** can put on the line: the
middle, the middles of the top and the bottom side and the four corners. A
click on a point chooses its alignment, for every picked line. The list
stays, as the keyboard's way to the same choice.

- **Where they are**: the `align_points` of `build_preview`'s `lines`
  ([Along sketch lines](../../core/model-api/src/reference/build.md#along-sketch-lines)),
  on the first member's section as the preview shows it, a little in from
  its end A. The model works them out with the shift it places by
  (`edge.rs`, `line_shift`), so Rotate, Flip, Chain and Corners are in them.
  `inspectLines` puts them in the inspection's report; `alignTargets` makes
  the view's points from it, so they come and go with the preview.
- **Pick targets** (`Manipulator::target`): a `Toggle` with a name. It is no
  handle: white dots, the chosen one larger in `Select` in a white ring, the
  one under the pointer in `Hover`, all smaller while they would cover one
  another. Resting on one shows its name. The press is the overlay's, so a
  click never reaches Lines, and the camera and the active input stay.
- **Points at one place** (seen square to the sketch, a point on top lies
  over one under it): a click takes the nearest to the viewer, which is
  drawn on top. A press held still lists all within reach in the shared
  pick list (`view/PickList`), nearest first; the row under the pointer
  lights its dot, a click on a row is a click on its dot, and Esc or a
  click elsewhere closes the list. The release of the press chooses nothing.
- **Logs**: `BUILD profile align picked in the view: <align>`; the points as
  `Manipulator Profile lines_align.<n>[ (off)] at x,y`, `<n>` the place in
  Align's list from 0; `Target tooltip Profile lines_align.<n>: <name>`; the
  list as the view's own (`Pick list at`, `row`, `hover`, `chose`,
  `closed`), an item `Profile lines_align.<n> [<name>]`.

The sketch of the lines follows the preference *Hide a sketch when a feature
uses it*, as with any feature: with **None** it stays shown through every
Place and after Close, until its eye hides it.

Tests: `core/model-tests/build-frames/src/align_points_7752_tests.rs` (every
point to its alignment, reversed lines, quarter turns, Flip and Chain, placed
and after undo and redo; the sketch shown with None),
`tools/ui-build-line-align-reported-test.sh` (the reported design, a click, the
list, a held press, in both layouts).
