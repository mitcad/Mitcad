<!-- SPDX-License-Identifier: MIT -->
# Faces met only at a vertex, moved apart: the edge between them (3880)

mitcad#3880, after mitcad#3825 (GitHub mitcad/Mitcad#1333). Back to the
[port's README](../README.md).

## Overview

- **3880** intersects, in the offset without the complete intersection,
  two faces that met only at a vertex where the faces round that vertex are
  not all given one offset, and makes the images of a face's edges at the
  vertex meet that new edge instead of each other.
- The reported design: a folding stand of two hinged halves whose hinge
  clearances are opened with Offset Face. The yellow half's top kept two
  lines across it after Mirror and Combine Join (mitcad#3825 joined its
  bottom; the top was left with a vertex of 0.225 mm tolerance from the
  offset before the joins).

## The case

The outer half of the hinge: a plate 8 mm thick with a knuckle along its
end (a disc of radius 8 about the top edge's line, with a wedge down to the
bottom between lines tangent to it), the knuckle's profile cut out of the
first half of its length round the other half's middle knuckle, and a
tapered pin hole in the knuckle's end face. The knuckle's cylinder (convex)
and the cut's cylinder (concave) are one surface; they and the knuckle's
end face meet the flat top at one corner. The top and the end face share
only that vertex.

MitCad's Offset Face (`move_faces`, `geometry/src/faceops.cpp`) moves the
end face, the pin hole's end, the cut's wedge side and its cylinder 0.3
into the body (`BRepOffset_MakeOffset`, Skin, sharp joins, own offsets per
face, without the complete intersection). The end face goes from y = 10 to
10.3, the cut's cylinder to radius 8.3. The top's edges on the knuckle and
on the cut become two parallel lines 0.3 apart (x = 8 and x = 8.3), and the
top should get an edge from (8, 10.3, 8) to (8.3, 10.3, 8), shared with the
moved end face.

`BRepOffset_Inter3d::ConnexIntByInt` intersects the offsets of faces met
only at a vertex in the planar mode alone (every face planar). Here it did
not, and `BRepOffset_Inter2d::ConnexIntByInt`
intersected the images of the top's two edges at the vertex with each
other: finding no crossing, it joined them through one vertex at
(8.075, 10.3, 8) of tolerance 0.225. The result was valid, the top a face of
five edges and the end face without an edge to it.

## 3880: the edge between faces moved apart at a vertex

### 3880-brepoffset-faces-met-at-a-vertex-moved-apart-get-their-edge

- `BRepOffset_Inter3d::ConnexIntByInt` (new arguments: the faces' own
  offsets, the offset of the others and a map of vertices to fill): outside
  the planar mode, at a vertex whose faces are not all given one offset
  (`OffsetsDifferAt`), two of its faces that share no edge there or
  elsewhere (`StepPair`) are intersected as in the planar mode. An edge of
  it is kept only where, in each of the two faces, the images of the face's
  two edges at the vertex (both between faces at an angle) cross it, each
  nearest to the vertex, at two points apart (`StepBetweenImages`); where an
  edge is kept, the vertex goes into the map. Without that filter, a
  shelled block's inner top and roundings moved 2 mm (the lab's case
  2457-shell-roundings-offset) got such edges at a front corner far from
  the moved faces (two pairs at each of the corners (±32.33, 5.87, 47.34):
  a plane with a torus, a B-spline face with a cylinder), whose images of
  the faces' edges there do not cross them; they stayed untrimmed and the
  offset gave no shape. With every face at one offset, or without own offsets, nothing
  changes.
- `BRepOffset_MakeOffset::BuildOffsetByInter` passes the map to
  `IntersectEdges`, which passes it to `BRepOffset_Inter2d::ConnexIntByInt`.
- `BRepOffset_Inter2d::ConnexIntByInt`: at such a vertex, where both edges
  of the face's wire round it have images, the new edge in this face's
  offset is taken as patch 2418 takes the image of a vanishing tip's edge:
  the images of the edges before and after the vertex each meet it, not each
  other. Its orientation in this face is set (in this face's list only) so
  that it runs from its crossing with the image of the edge before the
  vertex to its crossing with the image of the edge after it, taken as
  those images run in the offset face (`StepOrientation`): the intersection
  orients an edge between faces met at a vertex as a concave one, and the
  loops follow the orientations. Where its two crossings are one point (the
  end face moved alone: the top's edges stay in line) or cannot be told, the
  vertex is treated as before.

## Reports and tests

- Port test: `geometry/tests/port/p3880-offset-faces-met-at-a-vertex-moved-apart.cpp`
  (ctest geometry.port.3880), and the lab's case 3880-hinge-step; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3880).
- MitCad: `cli.combine_join_flat_seams_reported` (the reported stand
  rebuilt: the top of each body one face after the joins).
