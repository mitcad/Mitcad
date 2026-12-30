<!-- SPDX-License-Identifier: MIT -->
# A short edge whose ball touches its faces only past its ends (6218)

mitcad#6218. Back to the [port's README](../README.md).

## Overview

- **6218** rounds an edge that is short beside the radius, where the ball
  touches one of its faces only before the edge's start and the other only
  past it. Before, such a rounding failed: no start was found, or one with
  the ball resting on an edge at the end.

## The case

A bore of radius 11.75 with a bevel of 1.5 at its mouth runs close under a
flat top, and a slot 1 wide runs along the top into the bore. Each side of
the slot meets the bevel in an edge of 0.651 mm between the bore and the top.
The slot's sides are only 0.46 mm high there. The two edges are rounded
with 3.

The edge slants at 45 degrees to the slot's side, whose long edges run along
the bore. Seen along the edge (0 to 0.651), the ball's contact lies in the
slot's side only while the section is between -2.889 and -2.143, and in the
bevel only while it is between -0.293 and 0.873. Both contacts are in their
faces, but never in one section:

| Radius | On the slot's side | On the bevel | Before |
|---|---|---|---|
| 0.2 | overlapping | overlapping | built |
| 1 | -0.983 to -0.297 | -0.056 to 0.700 | a corner failed |
| 3 | -2.889 to -2.143 | -0.293 to 0.873 | a corner failed |
| 5 | -4.648 to -3.862 | -0.656 to 1.084 | the walk failed |

`StartSol` looks for a section with both contacts in the faces at eleven
places along the edge. Its solver found the ball at each of them, and each was
turned down because one contact lay outside its face. `StartSolOverflow` then
finds a start with 1 and 3 all the same: the ball touches the bevel and rests
on the edge between the slot's side and the top (port patch 6340 lets a side
rest on an edge also where the face beyond it is wider than the ball). That
walk succeeds, over a sixteenth of the edge, and then the corners fail
("Failed to get p-curve of edge", "an edge met twice in the
parsing of edges and faces"). The edge the ball rests on leaves the end's
vertex and has the end's own face on its other side: it is no ledge beside
the rounding.

The reported design cuts the slot first and makes the bevel after it, as a
chamfer of the rim, an arc open at the slot. The body is the same; the cone's
angles start at the slot's edge. The walk's contact on the bevel then lies at
an angle of 12.2, the face's parameters end at 6.2: a whole turn apart.

## 6218: walked over both faces' surfaces, cut in the faces

### 6218-chfi3d-short-edge-whose-ball-touches-its-faces-only-past-its-ends

`ChFi3d_Builder::RoundingTouchingPastEnds` (new), called by
`PerformSetOfSurf` where a rounding's computation failed, or where its walk
rested on an edge that leaves one of the rounded edge's end vertices:

- It takes one convex edge with a constant radius, each end at a vertex of
  three edges cut by the one other face there, and no other rounding at
  either vertex. Along a concave edge the ball rolls on the edge its face
  ends at instead, so such an edge is not taken.
- The guide is run on past both ends by twice the radius, and both faces'
  surfaces past their edges (`ChFi3d_FaceWidenedAsIs`: a cone's not past its
  apex, a periodic one's by less than a period). The ball is walked over them
  as over any faces.
- Each contact is cut where it comes into its own face and where it leaves it
  (`ChFi3d_ContactInsideFace`). It must do so once, across an edge with the
  face at the one end and an edge with the face at the other, at no vertex.
  On a periodic surface it is looked at in each period that the face's box
  meets, and moved into the one it is found in.
- The piece then stands as a walk that left its faces across those edges,
  and the corners cut the blend with the faces at the ends as before.

The rounding is as before where a contact does not run so, or where some
section has both contacts in the faces (the walk then failed for another
reason). A walk that touched both faces, or rested on an edge that leaves no
end vertex, is not looked at. The radius, the
edge and the faces are the given ones. `MITCAD_TRACE_FILLET_WALK` prints the
two stretches, or why the rounding was not taken.

## Reports and tests

- Port test:
  `geometry/tests/port/p6218-rounding-of-a-short-edge-touching-past-its-ends.cpp`
  (geometry.port.6218), and the lab's cases
  6218-short-edges-of-a-slot-and-a-bores-bevel and
  6218-short-edges-of-a-slot-and-a-bevel-made-after-it; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#6218).
- MitCad: `cli.ipt_slot_beside_bevel_reported`, the reported design
  (`tools/cli/ctests/ipt-reported-6209.cmake`).
