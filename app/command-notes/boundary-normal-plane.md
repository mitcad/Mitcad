<!-- SPDX-License-Identifier: MIT -->
# Boundary Surface: leaving a plane at right angles (mitcad#6981)

GitHub mitcad/Mitcad#1961: the half of a symmetric part leaves its mirror
plane squarely, by picking the plane itself
([the API reference](../../core/model-api/src/reference/sweeps-surfaces.md#leaving-a-plane-at-right-angles)).
It goes on from [Boundary Surface: a network meeting
faces](../COMMANDS.md#boundary-surface-a-network-meeting-faces-mitcad4571).

- **Boundary Surface** › Network › **Own Continuity**
  (`curve_continuity`): each row has **Meets** (`meets`), Along Face
  (`face`, at first) as before or Normal to Plane (`plane`), which shows
  **Plane** (`plane`: an origin or construction plane or a planar face) in
  Face's place. The row's entry gets `normal_to` instead of `to_face`
  (`addCurveContinuity`). Refused in words on the row: no plane picked, an
  edge (it meets the face beside it).
- **Boundary Surface** › Fill a Loop › **Normal to Plane**
  (`normal_planes`, shown while sketch curves are picked): rows added with
  Add Curve, each `curve` (one of Boundary Curves), `plane` and
  `continuity` (G1 or G2, which make the same surface in a loop). The
  loop has one entry of each sketch's curves, so a row is for all of
  them, in place of Tangent to Sketch Plane (`addNormalPlanes`). Refused in
  words on the row: a curve of no sketch in the loop, a sketch in two rows,
  no plane picked. A row without a curve changes nothing.
- **Editing:** `load` brings the rows back (`loadCurveContinuity`,
  `loadNormalPlane`). `canEdit` takes a `normal_to` with G1 or G2 that the
  Plane field shows; a fixed plane written by a script is none.
- **The log:** a network's `, own continuity g1 normal to plane, …`; a
  loop's `, normal to <n> planes`.
- **Tests:** the UI test `tools/ui-boundary-normal-plane-test.sh` (the
  input script `tools/ui-scripts/boundary-normal-plane.mitcad-ui`): the
  report's network with XZ picked in the Browser, added, reopened and set
  to G2; a loop's row, added and reopened.
