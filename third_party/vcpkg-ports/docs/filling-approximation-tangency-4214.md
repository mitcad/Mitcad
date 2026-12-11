<!-- SPDX-License-Identifier: MIT -->
# The filling's approximation kept tangent along its G1 boundaries (4214)

mitcad#4214, after mitcad#4146 (GitHub mitcad/Mitcad#1393). Back to the
[port's README](../README.md).

## Overview

- **4214** lets a filling (`BRepFill_Filling`, `BRepOffsetAPI_MakeFilling`)
  keep the tangency its plate has along the boundaries of order G1 or more
  when the plate is approximated by a B-spline surface: where the first
  approximation turns the plate's normal there by more than a given angle,
  the plate is approximated again with a criterion of distance and angle.
  Off by default; MitCad's Boundary Surface (Fill a Loop) asks for it.
- The reported design: a boundary surface over the free edges of separate
  surfaces round a hole, G1 to two swept surfaces whose edges are arcs that
  meet in line at a corner of the hole and bend opposite ways. Within about
  3 mm of that joint the fill's normal turned from the swept surfaces' by up
  to 0.05 rad, the turn swinging from sample to sample; beyond, under
  0.003 rad.

## The case

`BRepFill_Filling::Build` makes the plate (`GeomPlate_BuildPlateSurface`)
from points along each boundary, with the boundary's tangent plane at the
points of a G1 boundary, and approximates the plate by a B-spline surface
(`GeomPlate_MakeApprox` with `GeomPlate_PlateG0Criterion`): at most
`MaxSegments` patches (9 in MitCad's boundary fill, 3 x 3, the grid refined
evenly) of degree `MaxDeg` (8), the criterion only the distance from the
boundary's points. The tangency along the G1 boundaries is not checked.

Where the boundary turns sharply (two arcs of radius 5 meeting in line at a
joint and bending opposite ways: the boundary's curvature jumps from +1/5 to
-1/5 there), the plate bends sharply next to the joint, and a polynomial
patch across it follows the plate's points but not its normal. In the
synthetic case of the lab (the arcs' faces extruded along -x, three lines
closing the loop) the plate itself is tangent to both faces within 0.0013
rad (approximated with 100 patches of degree 12, the area the same within
0.002 mm2); OCCT's 3 x 3 patches turned the normal by up to 0.0232 rad
within 2.4 mm of the joint, swinging between 0.004 and 0.023 from one point
to the next. The plate's settings change nothing there (15, 30 or 60 points
on each curve, 2 or 4 iterations: 0.0232 to 0.0235); more patches do
(20: 0.012, 50: 0.008, 100 of degree 12: 0.0013), but refining the grid
evenly changes every filling.

OCCT's joint test of two G1 boundaries (`GeomPlate_BuildPlateSurface::
Intersect`) was looked at too: it leaves out the G1 constraints round a
joint it finds incompatible, in a wide zone where the two curves' 2D
tangents are opposite. In the lab's cases, untwisted and twisted faces
alike, it found the joint compatible (the normals equal, the mixed
derivatives' normal parts equal), so the G1 constraints reach the joint and
that test is not the cause.

## 4214: the approximation kept tangent

### 4214-brepfill-filling-approximation-keeps-tangency-along-g1-bounds

- `BRepFill_Filling::SetApproxG1Tolerance(angle)` and
  `BRepOffsetAPI_MakeFilling::SetApproxG1Tolerance(angle)` (0, the default,
  leaves the approximation as it is); DRAW: `fillingparam -g angle`.
- After the approximation as before, the plate's normal is taken at 65
  points along each bound of order G1 or more (closer together towards its
  ends, where two bounds meet) and compared with the approximation's normal
  there. When none turns by more than the angle, the approximation is kept
  as it is: such a filling is the same as without the patch.
- Otherwise the plate is approximated again with a criterion of both
  (`FillingG0G1Criterion`: the G0 criterion as before and
  `GeomPlate_PlateG1Criterion` at those points with the angle, each over its
  limit), cutting the failing patch one at a time (incremental) up to 16
  times `MaxSegments` patches, and that surface is kept when it turns the
  normal less. An approximation that throws keeps the first.
- MitCad's Boundary Surface (`geometry/src/surface_fills.cpp`, `fill`)
  asks for 0.002 rad; the fill's tangency is checked to 0.005 rad.
- Patch (`geometry/src/surfaces.cpp`, `patch_loop`, a loop with `g1` or
  `g2` edges) asks for 0.002 rad too, and the corner patches (setback and
  blend corners, `geometry/src/corner.cpp`; the patches over a dressup's
  remnants, `geometry/src/remnant_patch.cpp`; their filling in
  `geometry/src/corner_filling.hpp`) for half of the 0.01 rad they must
  meet the faces round them within (mitcad#4222,
  `geometry.filling_tangent_at_joints`).

## Reports and tests

- The port test: [opencascade-patch-tests.md](opencascade-patch-tests.md#4214).
- The OCCT lab case 4214-filling-g1-joint-of-two-faces-in-line: the
  synthetic S joint with the arcs run either way, the faces extruded or
  ruled and twisted 10 degrees, with and without the patch's angle.
- Report for OCCT (a reproduction with OCCT alone, DRAW): the lab case with
  `fillingparam -g 0` against a refined approximation (`fillingparam -a 12
  100`): 0.0232 rad against 0.0013 rad within 3.5 mm of the joint.
