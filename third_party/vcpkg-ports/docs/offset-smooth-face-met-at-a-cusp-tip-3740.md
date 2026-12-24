<!-- SPDX-License-Identifier: MIT -->
# A smooth face met at the tip of its cusp: the edge between the offsets (3740)

mitcad#3740 (MitCad Cloud report #1368: Shell of a plate whose corner cuts
are rounded to a full round, with some of its round end faces kept, 2 mm
inside with sharp joins), after mitcad#3599 and mitcad#3880.
Back to the [port's README](../README.md).

## Overview

- **3740** builds the offsets with sharp joins, without the complete
  intersection, where a face joined smoothly to its neighbours at a vertex
  is met there, and only there, by a face that meets its own neighbours
  there at an angle: the two faces' offsets are intersected, the new edge
  ends where it crosses the offsets of the smooth face's edges at the
  vertex, and the images of both faces' edges there meet it at those two
  points instead of each other.
- The case: the plate of [3599](offset-face-of-smooth-edges-3599.md)
  (80 x 80 x 20, its corners cut by cylinders of 30, the cuts' top and
  bottom edges rounded with 10, a full round) with one, two or three of its
  four end faces kept. The thick solid was not done with sharp joins, nor
  with rounded ones, nor the closed offset; MitCad's Shell refused in words
  (`geometry/src/faceops.cpp#point_meeting_error`). With the patch the
  sharp thick solids and the closed offset are built; the rounded join is
  unchanged by this patch (patch
  [5510](offset-arc-join-smooth-face-met-at-a-cusp-tip-5510.md) builds it).

## The case

Each end face is a disc of 10 in the plane x = 40 (or y = 40, and so on),
bounded by two half circles, one on each corner's torus. It meets the top
and the bottom only at a point, the tip of the cusp between the two
roundings: the top is tangent to both tori there, the end square to them,
and the two tori only touch there.

Moved 2 into the body, the top's offset (z = 18) and the end's (x = 38)
meet along a line, of which the wall takes 0.1 mm: between the points
where the offsets of the top's two edges (the tori's top circles, moved)
cross x = 38, at y = +-0.05003. On the end's offset, the sections with the
tori's offsets (two arcs of radius 8 about (y, z) = (+-0.05, 10)) touch
that line there, tangentially, and cross each other 0.0002 below.

The intersection join (`BuildOffsetByInter`) intersects the offsets of
faces along their common edges of an angle (`BRepOffset_Inter3d::
ConnexIntByInt`), and at vertices only in the planar mode (every face
planar) or, since patch 3880, where the faces round the vertex have
offsets of their own that differ. The top and the end share no edge, so
their offsets were not intersected. In the end's offset the arcs were cut
where they cross each other; in the top's offset, both of whose edges are
smooth (no intersection at the tip), the offset edges ran on to the tip's
offset at x = 40. The top's wall had no edge to the end's wall, and no
wall closed: the thick solid was not done (MitCad: the offset faces do not
close up), nor was the closed offset.

## 3740-brepoffset-smooth-face-met-at-a-cusp-tip-gets-its-edge

- `BRepOffset_Inter3d::ConnexIntByInt` (a new argument, the map
  `theTipVertices`): outside the planar mode, two faces that meet at a
  vertex and share no edge (`StepPair`) are intersected there whatever the
  offsets, where one of them has only smooth edges at the vertex and the
  other only edges at an angle (`CuspTipPair`; `EdgeKindsAt` reads the
  edges' kinds from the analysis). An edge of the intersection is kept
  only where it crosses the offsets of the smooth face's two edges at the
  vertex (`BRepOffset_Offset::Generated`, as `StepBetweenImages` does with
  the images of patch 3880) at two points apart, and the images of the
  other face's two edges there pass through those points, one each, within
  ten times their tolerance (`ImagesThroughTips`, a point's projection: they
  touch the edge there, and their crossing with it is not computed). The
  two points become the vertices bound to the vertex in `theTipVertices`,
  and the vertex is added to the step vertices of patch 3880. The two faces'
  enlarged offsets are kept (`MES`) only where an edge is kept: elsewhere
  nothing changes.
- `BRepOffset_MakeOffset::BuildOffsetByInter` passes the map to
  `IntersectEdges`, which passes it to `BRepOffset_Inter2d::ConnexIntByInt`.
- `BRepOffset_Inter2d::ConnexIntByInt`: at such a vertex, the offsets of
  the smooth face's edges are extended (as at a vertex with an
  intersection), and in the smooth face's offset they are the images that
  meet the new edge (no images of the intersection there: a fourth choice
  beside the three of the edges with and without images). In both faces
  the new edge is taken as patch 3880 takes it, oriented from the image of
  the edge before the vertex to that of the edge after it
  (`TipOrientation`, from the two vertices), and each image meets it at its
  own tip vertex (`TipVerticesOn`: the vertex on that image), put on both
  edges and oriented as `RefEdgeInter` orients a crossing
  (`TipVertexInter`), instead of a 2D intersection (a tangency on the end's
  offset). The faces beside the cusp (the tori) intersect the images of
  their two edges there as before, which cross transversally at the same
  points; their vertices are fused with the tip vertices.

Only the intersection join without the complete intersection, and only at
such a vertex; with every face planar nothing changes.

## Reports and tests

- Port test: `geometry/tests/port/p3740-offset-smooth-face-met-at-a-cusp-tip.cpp`
  (ctest geometry.port.3740), and the lab's case
  3740-full-round-plate-kept-ends; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3740).
- MitCad: geometry.shell_patterned_full_round_ends (the plate as a joined
  Circular Pattern of a rounded quadrant, Sharp with one, two beside each
  other, two opposite and three ends open, checked in full) and
  cli.shell_full_round_ends_reported (the reporter's design, the same
  selections, previewed and committed, the wall checked by volume and
  sections).
- The rounded join (`BuildOffsetByArc`) with an end kept failed on this
  plate with and without this patch; port patch
  [5510](offset-arc-join-smooth-face-met-at-a-cusp-tip-5510.md) builds it
  (mitcad#5510).
