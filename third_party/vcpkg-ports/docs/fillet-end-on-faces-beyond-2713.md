<!-- SPDX-License-Identifier: MIT -->
# A rounding's end past a narrow face, on the faces beyond grown up to it (2713)

mitcad#2713. Back to the [port's README](../README.md).

## Overview

A reported design's body (809 faces) has two recesses 3 deep with 45 degree
side slopes and vertical end walls, each over a pocket of its floor's size
whose vertical corners are rounded with 2. The pocket's corners are tangent
to the slopes' feet and to the end walls, so the recess floor is left only
as curvilinear triangles 2 across (0.86 mm² each, cusps at both tangent
points) at the recess's corners. One rounding of 3 takes the eight concave
edges between the end walls and the slopes. At its low end each rounding
takes its floor triangle away whole. The pocket's corner cylinder grows
2.24 up and its side wall 0.24 up to meet the rounding. The stored result
keeps 809 faces, and each corner adds 7.1676 mm³.

OCCT gave an invalid solid for one corner (open, unorientable, a second
shell of one face) in 0.04 s and an exception for the eight. MitCad's way
round a narrow face (`past_narrow_faces`, `geometry/src/dressup.cpp`) took
about 10 s a corner (74 s for the eight, a debug build) and continued the
floor's plane instead of growing the pocket's walls: one face more and
about 14 % more volume a corner. The import ran out of the item's time.

## 2713: the end on the faces beyond, grown up to the rounding

### 2713-chfi3d-rounding-end-taking-a-narrow-face-away-ended-on-the-faces-beyond

Where OCCT stopped: `ChFi3d_Builder::PerformOneCorner`. The stripe's end
section lies past the corner's vertex. The contact on the end wall runs on
down the wall to its far edge, and the contact on the slope leaves it
across the slope's edge with the pocket wall. No face holds both
(`FindFace` fails, an OnDiff end), so the corner went to
`PerformIntersectionAtEnd`. That routine cuts a rounding only with the faces
round the vertex (the two it rolls on and the floor triangle) and their
prolongation along an edge, and it built an open shell.

The change, `ChFi3d_EndOnFacesBeyond`, is called first at that point:

- **The configuration.** The vertex has three faces: the two the constant
  rounding rolls on (Fa, Fw) and the face at the end (Fv). Every vertex of
  Fv lies within the ball's width of the corner's vertex. The contact on Fw
  leaves it across an arc that runs from a vertex of Fv into a face W that
  does not hold the corner's vertex (the pocket wall). Besides its edges
  with Fa and Fw, Fv has one edge, with one face beyond it, B (the pocket's
  corner cylinder). B meets Fa along an edge La and W along an edge Lb,
  each from a vertex of Fv.
- **The points.** La is prolonged past its vertex to where its line meets
  the contact on Fa, A. La lies on Fa, which the rounding touches along the
  contact, so La's line only touches the rounding's surface there: the
  point is the curves' meeting, not a crossing of the surface. Lb is
  prolonged to the rounding's surface, P.
- **The cut.** The rounding is cut by B's surface from A to P and by W's
  from P to its point on the arc (`ChFi3d_ComputeCurves`, B's and W's
  bounds widened to the points). The contact on Fa now ends at A.
- **The growths.** La and Lb prolonged go into the data structure as curves
  on both of their faces, oriented as the edges they prolong, so that B and
  W grow up to the cut, as `JoinAcrossCorner`'s growths do.
- **Orientations.** The cut's piece on W runs from P and the piece on B to
  P. Each is oriented so that it goes on from Lb prolonged through P in
  that face's wire. On the rounding each piece is the other way round as
  oriented faces: its orientation in B or W composed with that face's and
  the rounding's orientations, reversed, as a cap on the face at the end
  and on the rounding are. (A left-of-the-curve test against a point of
  the face failed at the 0.24 high strip of the wall: the curved piece put
  the point on either side of its tangent.)
- **The face at the end.** Fv's edges are cut at their vertices, so that
  the builder drops them with it (as the consumed faces of the sliver and
  along-edge ends are dropped).

Where the corner is not of that kind the data structure is left as it was
and `PerformIntersectionAtEnd` runs as before. With
`MITCAD_TRACE_FILLET_WALK` set it prints A, P and the arc's point.

Result on the dumped input (the file's own state before the rounding):
each corner alone valid, 809 faces, 7.1674 to 7.1677 mm³; the eight at once
valid, 809 faces, one shell, 57.340465 mm³ against the stored 57.340536
(1.2e-6 relative), in 0.15 to 0.55 s.

Tests: `geometry.port.2713`
(`geometry/tests/port/p2713-rounding-end-on-the-faces-beyond-a-narrow-face.cpp`,
a synthetic block with the same corner) and
`geometry.fillet_corners_in_time_case` (the dumped case of
`MITCAD_GEOMETRY_CASES`); the before/after proof is in
[opencascade-patch-tests.md](opencascade-patch-tests.md#2713).

### The general corner (mitcad#2726)

The first version took one face beyond that met the end wall and the
pocket wall along edges from the face at the end, for constant roundings.
mitcad#2726 extends `ChFi3d_EndOnFacesBeyond` (in the same patch) to a
face at the end with several faces beyond it, to faces beyond that meet
neither face the rounding rolls on, and to variable roundings:

- **The path and the fan.** Fv's edges besides its two with the faces the
  rounding rolls on (F1, F2) must run as one path between those two
  edges' far vertices, each with a face beyond it. Round each vertex of the
  path, away from Fv, the faces are walked from the face before to the
  face after, each meeting the next along one edge from that vertex: from
  F1 round the path's first vertex, between consecutive faces beyond round
  the inner vertices, and round its last vertex to F2. That gives a chain
  of faces G1 ... Gn between F1 and F2 and the n + 1 edges between them
  (the fan). In 2713's corner the fan is the end wall's edge with the
  corner cylinder, the corner cylinder's with the wall and the wall's
  with the slope (the arc); G1, G2 the corner cylinder and the wall.
- **The fan's ends.** The first edge (F1 | G1) is either the arc the
  contact on F1 leaves its face across (the contact's point is the cut's
  end there, and the arc is kept from it on) or it is prolonged past its
  vertex to where its line meets the contact on F1 (the touch of 2713,
  the contact there ending at that point); the same for the last edge and
  F2. One of the two at least must be an arc.
- **The inner edges** are prolonged past their vertices up to the
  rounding's surface.
- **The cut.** The rounding is cut by each Gj's surface between its two
  edges' points (`ChFi3d_ComputeCurves`, the faces' bounds widened to the
  points, kept within a bounded surface's own bounds: a variable
  rounding's is a B-spline). Every prolonged edge goes into the data
  structure as a curve on both of its faces, as before.
- **Orientations.** Each piece of the cut goes on in its face's wire from
  the prolonged edge at its end (as the piece on the corner cylinder did)
  or else from the prolonged edge at its start (as the piece on the wall
  did); a piece between two arcs goes on into the arc at its end, which
  is kept away from its vertex. Where both rules apply, the trace shows
  they agree.
- **The ball's size.** A variable rounding takes the largest radius of
  its laws for the "narrower than the ball" test and the search ranges.

The synthetic cases (`geometry.port.2713`, lab case
`2726-end-on-faces-beyond-more-kinds`), each the 2713 block's corners
rounded with 3, one corner and the four at once:

| Case | Fan (faces beyond) | Chain without the patch | With the extension |
|------|--------------------|-------------------------|--------------------|
| facets: the pocket's corners cut by two facets each | touch, two crossings, arc (two facets) | one corner invalid (two shells, 27 faces), the four fail | valid, 25 faces, 7.4803082 a corner, the four 4 x that |
| slopes: all four sides sloped, corners rounded with 1.5 | arc, two crossings, arc (end wall below the end slope, corner cylinder, side wall) | valid, 23 faces (PerformIntersectionAtEnd manages it) | the same: valid, 23 faces, 2.4944053 a corner |
| slopes, corners cut by two facets of the 1.5 arc | arc, three crossings, arc | one corner invalid (29 faces), the four invalid | valid, 27 faces, 2.5080961 a corner, the four 4 x that |
| variable: 2713's block, radius 3, 2.6 at the middle, 3 | touch, one crossing, arc | invalid, one corner and the four | valid, 21 faces, 6.1869030 a corner, the four 4 x that |

The grown edges' heights match the rounding's cylinder: in the facets
case 3 sqrt 2 - 1, 2.1382940 and 3 sqrt 2 - 3 at the end wall's edge, the
facets' edge and the wall's edge; in the slopes cases 1.0557089 at the
corner cylinder's edges and 1.1290662 at the facets' edge.

Not covered: a face at the end whose other edges do not run as one path
(Fv with a hole, or an edge of Fv on neither the path nor the rounding's
faces), a fan whose edges round a vertex are not one per face (a seam at
the vertex), both contacts going on past the fan's end edges (no arc at
either end), and an inner edge whose curve ends before it reaches the
rounding (a bounded curve). Those go to `PerformIntersectionAtEnd` as
before.

### The fan along the far face (mitcad#4931)

The cut, the growths and the dropped edges after the fan is found are
`ChFi3d_EndOnFan` since port patch 4931, which also uses them for an end
past a step narrower than the ball: there the fan's faces are the ones
across the far face's edges from the vertex up to the arc its contact
ends on, and those edges (not a face at the end) are dropped
([opencascade-patch-tests.md](opencascade-patch-tests.md#4931)).
