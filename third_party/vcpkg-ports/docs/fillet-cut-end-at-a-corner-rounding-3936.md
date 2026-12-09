<!-- SPDX-License-Identifier: MIT -->
# A rounding cut to its end where its wall closes onto a corner rounding: 3936

mitcad#3936, a follow-up of mitcad#3912: a reported design's Fillet5, the
`.f3d` import's item 10. Back to the [port's README](../README.md).

## Overview

- **3936** cuts an analytic rounding whose contact leaves its wall (the
  wall closing to zero height) by the face beyond up to its end also where
  that face, at the end vertex, meets the cap's corner rounding instead of
  the cap: the corner rounding goes on from the cap tangentially across an
  edge on the line of the face beyond's edge with it, the end lies on that
  edge beyond the vertex, and the edge is cut there.

## The case

A prism 60 high whose caps' corners are rounded with 1 (the cap's flat
face from x = 1 to 19). Beyond the wall y = 13 two tongues stand on the
cap with a slot between them (x 9 to 12); each tongue's corner at the slot
is rounded with 7 down onto the cap, tangentially at x = 2 and x = 19, so
the wall under them is a sliver that closes to zero height there. At
x = 2 the cap goes on to x = 1 beside the rounding of 7; at x = 19 the
rounding of 7 reaches the cap exactly on the corner rounding's own tangent
line, so it meets the corner rounding along an edge (both tangent to the
cap there) and has no edge with the cap at the vertex (19, 13, 0).

The cap's edge along the wall (y = 13, x 2 to 19, in three pieces split at
x = 9 and 12) is rounded with 2 on both caps. The rounding leaves the wall
where the wall is lower than 2 (x < 6.899 and x > 14.101) and the roundings
of 7 cut it there: it ends in a point on the cap at (2, 11, 0) and
(19, 11, 0), and each rounding of 7 grows down to the cut (125.12 mm2, the
file's changed face 125.1189 mm2).

Since mitcad#3912's fix of Fillet3 (the corner roundings of 1 built at
their exact size) the body before Fillet5 is the file's exact body; built
0.1 % smaller before, the corner rounding's tangent line lay 0.001 beside
the rounding of 7's, the cap a strip 0.001 wide between them, and the
rounding came out as the file's.

## 3936-chfi3d-rounding-where-its-wall-closes-to-zero-height

The trace in the OCCT lab: the analytic (KPart) rounding of the three
collinear pieces is split where the contact on the wall leaves it across
the wall's arcs with the roundings of 7 (x = 6.899 and 14.101).
`ChFi3d_KPartCutToEnd` cuts each end piece by the face beyond (B, the
rounding of 7) up to where the other contact, on the cap Fo, meets the
edge Eq between Fo and B at the end vertex, prolonged beyond it. At x = 2
Eq is the rounding of 7's edge with the cap, and the end came out right.
At x = 19 B has no edge with Fo at the vertex: the function gave up, the
walk built the end piece from x = 14.101 on between the cap and the
rounding of 7 (a B-spline ending in a point on the vertex (19, 13, 0)
instead of (19, 11, 0)), and the vertex was closed as a singular corner:
the cap (218.6 mm2) and both roundings of 7 got self-intersecting wires
(BRepCheck_SelfIntersectingWire, BRepCheck_UnorientableShape) and the
solid 60 mm3 more than the body.

- `ChFi3d_EndEdgeOnTangentFace`: where B has no edge with Fo at V, B's
  edge Eq at V whose other face Ft (the corner rounding) goes on from Fo
  tangentially across an edge Et of Fo at V, Et and Eq straight from V the
  opposite ways.
- `ChFi3d_KPartCutToEnd`: with such an Eq the end lies beyond V, where the
  other contact meets Eq's line (checked on the surfaces of B and Fo as
  before), and within Et. Eq is prolonged to that point Q on Ft and B,
  and Et is cut at Q with the transition of a contact ending on an edge of
  its face: its piece from Q to V is given up on both sides, under the
  blend on Fo's side and under Eq's prolongation on Ft's. The corner
  rounding then has its edge with the cap up to Q and its edge with the
  rounding of 7 from Q on.

Without such a configuration nothing changes: the function returns where
it did.

## Reports and tests

- Port test `geometry/tests/port/p3936-cap-rounding-past-a-wall-closing-at-a-corner-rounding.cpp`
  (ctest geometry.port.3936), OCCT alone: the cap of the case built from
  three prisms, also mirrored; the cap's edge rounded with 2 as MitCad
  rounds it and plainly.
- OCCT lab cases `3912-cap-edge-pieces` (the reported body before Fillet5:
  not valid and 25477.69 without the patch, valid and 25396.0100 with it,
  the file's 25396.024; each cap and each piece alone valid too) and
  `3936-cap-rounding-past-a-wall-closing-at-a-corner-rounding` (the
  synthetic cap, as built and mirrored, mitcadblend and blend: not valid
  without the patch, valid with it, 10.8065 taken away). The lab's shared
  set (196 cases): only 3912-cap-edge-pieces differs and
  3638-offset-arc-join-volume (its edge order varies from run to run).
  OCCT's blend and chamfer groups: 670 the same, 37 failing with and
  without the patch, 47 skipped.
- MitCad: `cli.f3d_wall_closing_rounding` (the reported design by its
  content id).
