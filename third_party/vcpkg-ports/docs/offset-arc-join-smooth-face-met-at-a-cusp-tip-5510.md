<!-- SPDX-License-Identifier: MIT -->
# A smooth face met at the tip of its cusp, rounded joins: the edge between the offsets (5510)

mitcad#5510 (MitCad Cloud report #1368: Shell of a plate whose corner cuts
are rounded to a full round, with some of its round end faces kept, 2 mm
inside with Rounded), after mitcad#3740.
Back to the [port's README](../README.md).

## Overview

- **5510** builds the offsets with arc joins where a face joined smoothly
  to its neighbours at a vertex is met there, and only there, by a face
  that meets its own neighbours there at an angle: the two faces' offsets
  are intersected, and the new edge's two ends are given to the edges that
  meet there (the offsets of the smooth face's edges and the sections of
  the other face's offset), instead of a 2D intersection of edges that only
  touch there. Patch [3740](offset-smooth-face-met-at-a-cusp-tip-3740.md)
  does the same for the intersection join.
- The case: the plate of 3740 (80 x 80 x 20, its corners cut by cylinders
  of 30, the cuts' top and bottom edges rounded with 10, a full round) with
  one, two (beside each other or opposite) or three of its four end faces
  kept, shelled 2 mm inside with Rounded. Before, the thick solid was not
  done, nor the closed offset that MitCad's cavity takes, and MitCad's
  Shell refused in words (`geometry/src/faceops.cpp#point_meeting_error`);
  the reporter's Rounded shell of the design worked in 0.83.0. With the
  patch each is built, the same solid as the sharp join's.

## The case

As in [3740](offset-smooth-face-met-at-a-cusp-tip-3740.md#the-case): each
end face is a disc of 10 in the plane x = 40 (or y = 40, and so on) that
meets the top and the bottom only at the tip of the cusp between the two
roundings; the top is tangent to both tori there and the end square to
them. Moved 2 into the body, the top's offset (z = 18) and the end's
(x = 38) meet along a line, of which the wall takes 0.1 mm: between the
points where the offsets of the top's two edges (the tori's top circles,
moved) cross x = 38, at y = +-0.05003. The sections of the end's offset
with the tori's offsets end at those points, touching that line there.

Inside, every edge of the plate is smooth (the top and the bottom with the
tori) or convex (the ends with the tori): no edge gets a tube and no vertex
a sphere, and the arc join's offset is the faces' offsets cut by their
intersections along the convex edges (`BRepOffset_Inter3d::ConnexIntByArc`,
its first step; the tubes' steps have nothing to do here). The top and the
end share no edge, so their offsets were not intersected (the lab's trace
after the 3D intersection, one end kept: the end's offset had only its two
sections with the tori's offsets, each from (+-0.05003, 18) to
(+-0.05003, 2) on the plane 2 inside the end, and the top's offset was not
among the faces touched). The 2D intersection cut the top's offset edges
at those points (in the tori's offsets), the end's offset had no loop
(no image after the loops), the shells did not close, and the offset
ended with no shape (`SelectShells` left none: not done).

## 5510-brepoffset-arc-join-smooth-face-met-at-a-cusp-tip-gets-its-edge

- `BRepOffset_Inter3d::CuspTipsByArc` (new), called by
  `BRepOffset_MakeOffset::Intersection3D` right after `ConnexIntByArc`,
  for the arc join only: at each vertex of the faces offset that has no
  sphere, for each pair of its faces that share no edge, where one has
  only smooth edges at the vertex and the other only edges at an angle
  (`CuspTipPair` and `EdgeKindsAt` of patch 3740), both with offsets and
  not yet intersected, the offsets are intersected
  (`BRepOffset_Tool::Inter3D`, the bounded offset faces).
- An edge of that intersection is kept where it runs from one side of the
  cusp to the other: across each of the angled face's two edges at the
  vertex lies a face beside the cusp; the smooth face's offset shares an
  edge with that face's offset (the offset of their smooth edge), and the
  angled face's offset a section with it (from `ConnexIntByArc`). Each end
  of the kept edge lies on one side's shared edge (within ten times its
  tolerance) and is an end of that side's section (within a tenth of the
  new edge's length). Exactly one such edge, on two different shared
  edges and sections, or nothing is done there.
- The new edge's two vertices are put on those edges (`PutTipVertex`: the
  point projected on the edge's curve, the vertex's tolerance widened to
  the distance, added to the edge's descendants, oriented as
  `BRepAlgo_Loop::CutEdge` reads them): each section is kept whole from
  there, and each shared edge is kept away from the tip (its end nearer
  to the vertex is cut off). The new edge is stored on both faces
  (`Store`), whole.
- The pairs of edges that meet at those points (each shared edge with its
  section and with the new edge, each section with the new edge) are kept
  in `GivenMeetings`; `MakeOffsetShape` puts them into `myEdgeIntEdges`
  before `Intersection2D`, so that `BRepOffset_Inter2d::Compute` does not
  intersect them: they only touch there, tangentially, which the 2D
  intersection misses or finds a little apart from the given point.

Only the arc join, and only at such a vertex; elsewhere nothing changes.

## Reports and tests

- Port test: `geometry/tests/port/p5510-offset-arc-join-smooth-face-met-at-a-cusp-tip.cpp`
  (ctest geometry.port.5510), and the lab's case
  3740-kept-ends-fresh-plates (its `-a` rows); see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#5510).
- MitCad: geometry.shell_patterned_full_round_ends (the plate as a joined
  Circular Pattern of a rounded quadrant, Sharp and Rounded with one, two
  beside each other, two opposite, three and all four ends open, each
  checked in full) and cli.shell_full_round_ends_reported (the reporter's
  design, the same selections, Rounded too, previewed and committed, the
  wall checked by volume and sections).
- MitCad's refusal of a wall that fails where two kept faces meet only at
  a point (`point_meeting_error`) stays for the cases the kernel still
  cannot build.
