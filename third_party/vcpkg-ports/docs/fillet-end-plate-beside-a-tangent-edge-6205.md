<!-- SPDX-License-Identifier: MIT -->
# A rounding's end closed by a plate beside a tangent edge (6205)

mitcad#6205. Back to the [port's README](../README.md).

## Overview

- **6205** takes a border of the plate that closes a rounding's end from a
  projection only where the projection runs between the border's two points.
- The reported design: a rib that meets a hub, the rib's inner edges rounded
  first and the edge between hub and rib last, on both sides of a plane of
  symmetry. On one side the last rounding was built with an edge 0.84 mm off
  its vertex.

## The case

The edge between the hub and the rib's back ends at a vertex where three
faces meet: the hub, the rounding of the rib's inner edge and the rounding of
its foot. The last two meet along a tangent edge. The rounding of the first
edge ends there with one rounding and two sharp edges, so
`ChFi3d_Builder::PerformMoreThreeCorner` closes it with a plate.

For the plate's borders beside a tangent edge, `CurveHermite` lays a curve
from the rounding's end to the other sharp edge across the tangent edge and
projects it onto the faces on both of its sides. In the reported body that
curve bulges to one side of the tangent edge over its whole length. On the
other side's face the projection found only the 0.0136 mm where the curve
touches the tangent edge. That was taken as the border from the tangent edge's
point to the vertex, 0.84 mm on. The edge was tied to both vertices, and the
vertex's tolerance grew to 0.840041 mm.

OCCT's check of the shape passes such a result, because the vertex's
tolerance covers the gap. MitCad's fillet refuses it (mitcad#5974): a vertex
0.84 mm off in a rounding of 2 mm is not the rounding asked for.

## 6205: the border between its own points

### 6205-chfi3d-rounding-end-closed-onto-its-corner

A projection misses its points where one of its ends is off its point by more
than ten times the corner's tolerance (1e-3 mm) and by more than half the
distance between the points. An end where the projection on the other side of
the tangent edge goes on is in its place (`ChFi3d_EndOff`, see
[below](#where-the-two-projections-meet-on-the-tangent-edge)). In the place of
a border that is missed:

- **One point.** Where the two points are one within the corner's tolerance
  (1e-4 mm), no border is needed. The kernel left the border out only below
  1e-7 in the face's parameters.
- **The edge's own stretch** (`ChFi3d_StretchToVertex`). Where both points lie
  on the tangent edge and one of them is its vertex at the corner, the face
  ends along that edge between them. The edge's curve on the face, from one
  point to the other, is the border. The reported body takes this way.
- **Drawn between the points.** Elsewhere the border is the curve that
  `CalculBatten` draws on the face from one point to the other, as the kernel
  does where nothing is projected.

A projection that does run between its points is used as before.
`MITCAD_TRACE_FILLET_WALK` prints which way a border took.

On the reported body the result now has no edge off its vertices. Its largest
vertex tolerance is 0.0034 mm, about that of the given body (0.0032 mm).

### Where the two projections meet on the tangent edge

The needle tips of port patch 4024b are closed by a plate of seven curves, two
of them the projections of one laid curve onto a plane and onto the cylinder
the plane is tangent to. The curve crosses the tangent edge, and both
projections end at the crossing, (-13, 48.3533, 50). The point the corner keeps
for the edge is another one: its set-back of 4.6 mm from the tip.
`CurveHermite` moves it to the crossing only where the laid curve itself
touches the edge.

The patch's first form measured both projections against that point. It
redrew the plane's border to it, kept the cylinder's border from the
crossing, and the plate no longer had one outline: 33.16 mm² instead of
19.67 mm² (a design of `f3d.corpus_designs` in a bundle check). The two
projections are now seen to go on from one another, and both are used as
before the patch. In the bodies the patch is for they do not meet: the
projection on one side is a touch of the edge at one end of the border.

## Reports and tests

- Port test: `geometry/tests/port/p6205-rounding-end-closed-on-a-tangent-edge.cpp`
  (geometry.port.6205), and the lab's case
  6205-rounding-end-on-a-tangent-edge; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#6205).
- MitCad: `core.fillet_rib_hub_reported`, the reported design
  (`core/tests/test_fillet_rib_hub_reported.cpp`).
