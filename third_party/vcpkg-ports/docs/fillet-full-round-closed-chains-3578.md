<!-- SPDX-License-Identifier: MIT -->
# A full round of closed chains of lines and arcs (3578)

mitcad#3578, the reported design of GitHub mitcad/Mitcad#1156. Back to
the [port's README](../README.md).

## Overview

A plate 40 thick whose outline is a closed tangent chain of lines and arcs
(a stadium: straight runs of 150 joined by half circles of 45), its top and
bottom outlines rounded with 20, half the thickness: a full round. The two
roundings take the side faces away, face by face, and meet in one line all
round at mid height.

OCCT computed every blend right: on each side face the bottom rounding's
contact is the top one's (0153's pair, recorded as a ride with the face
itself standing for the support, ApplyRides). The result had the right
faces (the two flat faces, a cylinder and a torus above and below each
side face) and the right volume, but its shell was open along the meeting
line: an invalid solid. MitCad then built the rounding 0.1 % smaller
(19.98, `kShrink` in `geometry/src/dressup.cpp`), with a strip 0.04 high of
every side face removed afterwards, so the flat faces' outlines lay 25.02
from the middle instead of 25.

## 3578: a ride's ends at junctions of the stripes' SurfData made one point

### 3578-chfi3d-full-round-of-closed-chains-meeting-on-one-contact-line

- `ChFi3d_Builder::ApplyRides`, where B's points on the line become A's:
  that step takes the stripes' own end points (`ChFiDS_Stripe::IndexPoint`),
  right where the ride's SurfData are the stripes' only ones (0153's plate,
  0270's rib). Each closed chain here is one stripe of four SurfData (the
  line, the arc, the line, the arc), and each side face's ride lies between
  two junctions of them, where the stripes have no point of their own:
  ChFi3d_FilDS made a point there for each stripe, so the two blends'
  common line ended at two pairs of points a hair apart and the edges
  along the meeting line bounded one blend each. Now an end of a whole ride
  that lies at a junction of A's or B's SurfData, not at the matching end
  of its stripe, is recorded (`ChFi3d_RideJunctions`), and once both
  stripes are in the data structure the points there are made one
  (`mergePointsAt`, as 1721's part rides do at their ends). Rides whose
  SurfData are their stripes' ends keep the stripes' end points as before.

## Reports and tests

- Port test `geometry/tests/port/p3578-full-round-of-closed-chains.cpp`
  (ctest `geometry.port.3578`), OCCT alone: the stadium and a box
  150 x 90 x 40 whose upright edges are rounded with 20 first (its
  corners' tori close to a point), their top and bottom outlines rounded
  with 20: one valid closed solid each, no side face left, the volume the
  core's prism plus the half disc swept along the core's outline.
- MitCad's dressup: `geometry/tests/test_fillet_full_round_closed_chain.cpp`
  (ctest `geometry.fillet_full_round_closed_chain`): the same bodies built
  at the exact radius with no note or information, the flat faces' areas
  the core's; on the reported design `cli.pattern_on_path_run_reported`
  expects the exact outline (300 + 50 pi = 457.080 mm).
- OCCT lab case `3578-full-round-of-closed-chains`: before the patch the
  stadium and the rounded rectangle at 20 are invalid (the shells not
  closed, 15 vertices where the body has 12), after it valid, the volumes
  699241.741204 and 454572.251468 (the exact ones); at 19.98 the same both
  ways. Of the lab's shared set (142 cases) only that case differs; OCCT's
  blend and chamfer groups: nothing fixed, broken or changed.
- Report for OCCT: the two bodies above with `BRepFilletAPI_MakeFillet`,
  the faces right and the shell open along the line where the roundings
  meet.
