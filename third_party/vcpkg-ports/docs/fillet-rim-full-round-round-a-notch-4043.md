<!-- SPDX-License-Identifier: MIT -->
# A rim's full round whose contacts part round a notch (4043)

mitcad#4043, a follow-up of mitcad#4037: the stress corpus' S8631 (the
notched spline plate of [notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md)
hollowed to 0.2 walls with the top removed, the rim's outer chain and its
inner edge rounded 0.1) was refused, and mitcad#4037 traced it to the full
round, not to the outline's seam. Back to the [port's README](../README.md).

## The case

A hollow's rim is 0.2 wide; its outer chain (the outline) and its inner
chain (the cavity's edge) are rounded 0.1 each, so the two roundings'
contacts on the rim's top are one line along the rim (a full round). At a
notch (a cylinder of 0.24 from z = 0.5 up, centred on the outline; the
cavity kept 0.2 off it by a cylinder of 0.44 from z = 0.3 up) the rim wraps
round it, and the notch's arcs are not rounded: the top is consumed along
the rim and survives only round the notch, where the two contacts part.
The inner rounding ends at the cavity's arc, its corner (the cavity's
cylinder carried on) ending its contact on the top 0.43 from the notch's
axis; the outer one ends on the notch's wall, its contact on the top
running on to the notch's arc, 0.22 from the axis.

Each rounding alone builds, and with 0.09 (a strip of the top left between
the two) both build. With 0.1 both failed, with the notch 1e-4, 3 or 20 mm
from the spline's closing point and on a stadium plate (straight runs and
half circles) alike: no ride was recorded for the pair (each kind of ride
took a stripe of one SurfData on the face, both stripes or the one ridden
on; here both stripes are of several SurfData on the top: five each on the
stadium, two and eleven on the spline plate), and the check for crossing
blends (`ChFi3d_StripeEdgeInter`) threw on the two contacts lying on each
other. The un-notched hollows' rims, both loops closed and the top
consumed all round, failed the same way (on the stadium and on the spline
plate).
mitcad#4037 saw the inner stripe run on past its spine to the notch's arc
across the outer one's contact: that is the stripe's ordinary run-on, cut
back by its corner; the walks of the outer one near the notch are its own
walks, which succeed.

## 4043-chfi3d-full-round-of-a-rim-whose-contacts-part-round-a-notch

Built in the OCCT lab on dev's chain (lab cases
`4043-rim-full-round-parting-round-a-notch` and
`4037-notched-plate-rim-rounded-at-the-closing-point`, the data structure
traced with temporary traces, not kept):

1. **The ride.** Where rides are found (`ChFi3d_Builder::Compute`), two
   stripes, both open or both closed, at least one of several SurfData on
   a face F, F no strip between their edges, each SurfData of one along
   one of the other's (`rimRideOf`, `contactsAlong`, within ten times the
   approximation tolerance: the spline plate's two contacts lie 6.3e-6
   apart, the cavity's edge being an approximated offset), and open
   chains of contacts on F ending at the same points (both run on to the
   notch's arc before their corners), are a ride: the one along the other
   rides on it, F standing for the support. Which of two open stripes
   rides is settled in `ApplyRides`, once the corners have cut the ends:
   the one whose contacts then lie along the other's (on the stadium,
   whose junctions coincide, both did before the corners). `ApplyRides` then splits the
   other's SurfData at the rider's ends and junctions, as for a rider of
   several SurfData before (a contact running over F's seam), and the
   points there are made one; past the rider's ends the other's contact
   bounds what is left of F, with the rider's corner cuts and the arcs
   about the notch.
2. **The rider's line in its own period.** The line ridden on is projected
   onto the rider's surface for its new contact curve there. On the
   stadium's analytic blends (the inner rounding's cylinders and tori) the
   projection landed a period away from the rider's own contact curve, and
   the sections at the rider's junctions, made from the curves' points,
   were three quarters of a circle instead of a quarter (their tolerance
   0.4, the solid invalid, 1.24 mm3 short). The projected curve is now put
   in the period of the rider's own curve.

Results (lab case `4043-rim-full-round-parting-round-a-notch`; "parts" is
the walls less what each rounding alone takes, in boxes 2 and 3 across
about the notch's axis from z = 0.55 up, the two roundings' takes being
apart but for their common line; "full" the un-notched hollow rounded on
both loops, in boxes 0.8 across 1.5 and 10 mm along the rim from the
notch; all to 1e-5 mm3):

| Case | Before | With the patch |
|---|---|---|
| stadium, the rim 0.1 on both chains | failed | one valid solid, 25 faces, 66.7817 mm3: the walls (67.0828) less each rounding's take alone (0.1519 and 0.1491), near the notch and in the whole; what is left of the top one face round the notch |
| un-notched stadium, both loops | failed | one valid solid, the walls less each loop's take |
| un-notched spline plate, both loops | not one valid solid | one valid solid (the "full" reference) |
| spline plate, the notch 3 mm from the closing point (lab q3) | failed | one valid solid; parts and full |
| spline plate, the notch 20 mm from it | failed | one valid solid; parts and full |
| spline plate, the notch 1e-4 from it (lab q10, S8631's place) | failed | failed: the outer chain's end carried across the seam, mitcad#4044; with patches 4044 and 4171 one valid solid (section 4171 below) |
| the rims 0.09 on both chains (a strip left) | valid | valid, the same (no ride: the contacts part) |

The lab's shared set (224 cases): besides this case only
`4037-notched-plate-rim-rounded-at-the-closing-point` (its q3 row at 0.1 now
one valid solid) and `3638-offset-arc-join-volume` (its edge order varies
from run to run) differ.

S8631 itself (the notch 1e-4 from the closing point) also needs the
one-face corner at an end carried across the seam (mitcad#4044, the other
follow-up of mitcad#4037); its stress rerun needs a MitCad build and is
left to the orchestrator's runs.

## 4171-chfi3d-rim-full-round-whose-stripes-part-at-other-points

mitcad#4171, the third item of mitcad#4043: the rim's full round with the
notch 1e-4 from the closing point (lab row `q10_rim_outer_inner_0_1` of
`4037-notched-plate-rim-rounded-at-the-closing-point`, the stress corpus'
S8631). Built in the OCCT lab on dev's chain with patches 3739, 4043 and
4044 (4044 carries the outer chain's end over the seam to the notch wall's
edge and runs the contact on the top on to the notch's arc), lab case
`4171-rim-full-round-stripes-part-at-other-points`; traced with temporary
traces, not kept.

1. **First wrong point (the hand-built hollow).** With patch 4044 both
   chains' contacts on the top end at the same points, (499.848770,
   0.443205) past the notch and (499.898392, 0.011101) on its near arc, as
   with the notch away. But patch 3739 splits the outer stripe's end piece
   back eight widths from the seam's crossing: its two SurfData on the top
   meet at (499.946483, -0.582891), 0.6 mm short of the notch, inside the
   inner stripe's last SurfData (from (499.944866, -2.432532) to the end;
   the inner chain is ten edges). Each stripe's contacts lie on the other's
   line (6e-6 apart), but neither's each along one SurfData of the
   other's: `rimRideOf` found no ride, and the check for crossing blends
   (`ChFi3d_StripeEdgeInter`) threw ("fillets have too big radiuses"), the
   outer contour faulty with no faulty vertex. With the notch 3 mm away the
   outer stripe's walk crosses the seam and its SurfData meet at the seam's
   crossing on the top, (499.900489, -0.009878), where two of the inner
   one's meet too: the junctions agree.
2. **The split.** `splitAtJunctionsOf`: where every point of one stripe's
   contacts on the face (17 per SurfData) lies on the other's within the
   ride's tolerance (and `rimRideOf`'s other conditions hold: both open or
   both closed, the chains ending at the same points, the face no strip),
   that stripe's SurfData are split (`splitSurfDataAt`) at the other's
   junctions lying inside their contacts; then it rides, as where the
   junctions agree. The inner stripe is split at (499.946485, -0.582891),
   2e-6 from the outer one's junction (the two contacts are that far apart
   there).
3. **The end on the line's bound.** That split point's foot on the outer
   SurfData's line falls on the line's bound, and the bounded projection
   in `partOfContact` missed it (it found only a point 1000 mm away). An end
   of the part (not a sample between) now takes the line's nearer bound
   when it lies there within the tolerance.
4. **S8631's own hollow (by the offset).** The offset hollow's cavity edge
   is one edge, so the inner stripe is one SurfData, running the other way
   round. At `rimRideOf` the outer stripe's SurfData lie along it and the
   outer one rides. Once the corners have cut the inner stripe back to
   (499.917959, -0.197625) and (499.820584, 0.650960), past the outer one's
   ends, neither lay along the other in `ApplyRides` and no rider was
   settled; the check for crossings threw as before. `ApplyRides` now makes
   the same split there (the inner stripe at the outer one's junction, then
   it rides).

Results (lab case `4171-rim-full-round-stripes-part-at-other-points`, all
volumes in boxes from z = 0.55 up, to 1e-5 mm3). With the notch 1e-4 from
the closing point, the commons of boxes about the notch's axis come out
empty for the hollows themselves (booleans across the 1e-4 sliver of the
side between the seam and the notch's wall, as for the notched plate in
section 4044 of the plate's notes); by the notch the two boxes of lab case
4044 are used, beside the notch short of the side (2 by 2) and over the
rim short of the closing point (1.9 by 1.9), every compared common not
empty:

| Case | Before (patches 3739, 4043, 4044) | With the patch |
|---|---|---|
| the hand-built hollow, the notch 1e-4 from the closing point | failed (the check for crossing blends threw) | one valid solid, bopcheck finding only the hollow's own V/E; by the notch the walls less what each rounding alone takes (0.176681908 and 0.167735518 mm3 against 0.176681939 and 0.167735518), along the rim (boxes 0.8 across, 1.5 and 10 mm from the notch on both sides) the un-notched hollow's full round |
| S8631's hollow by the offset (`offsetparameter 1e-7 p i`) | failed (the same) | one valid solid, bopcheck finding only the hollow's own V/E; in the same boxes the hand-built hollow's rounding to 2e-6 mm3 (the two hollows differ by as much) |
| the hand-built hollow, the notch 3 mm away | one valid solid (patch 4043) | the same (the junctions agree: no split) |

The inner edges alone rounded 0.1 give a solid that is not valid
(BRepCheck_IntersectingWires) with the notch 1e-4 and 3 mm from the
closing point, with and without this patch (follow-up mitcad#4180).

## 4180-intcurve-unresolved-tangency-zone-of-curves-apart

mitcad#4180, found while tracing mitcad#4171: the same hollows' rim with
its inner edges alone rounded 0.1 (the cavity's edges at the top, not the
arcs about the notch). On the spline plate the result was one solid but
not valid, `BRepCheck_IntersectingWires` on the rim's top, with the notch
1e-4, 3 and 20 mm from the closing point and on the un-notched plate
alike; the stadium's was valid. Traced in the OCCT lab on dev's chain
before patches 4171 and 4174 (both change the fillet, not the 2D
intersector; lab case `4180-rim-inner-rounding-alone-round-a-notch`, the
face's wires and curves with temporary DRAW traces and a temporary trace
in the intersector, not kept):

1. **The face.** The top keeps a strip 0.1 wide along the outline: its
   outer wire the outline with the notch's arc, its inner wire the
   rounding's contact (on q3 fourteen edges, one of them a B-spline of
   degree 13 with 194 poles along half the outline) with the carried
   cylinder's arcs round the notch. No two edges of the two wires come
   within 1e-3 of each other (the contact and the outline 0.0999958
   apart), and every edge's curve on the plane lies on its 3D curve
   (within 1e-5). The rounding is right.
2. **The check.** `BRepCheck_Face::IntersectWires` intersects each pair of
   edges of different wires on the face with `Geom2dInt_GInter` at 1e-10;
   for that long contact edge and the outline it returned one segment
   (DRAW's `2dintersect` the same at any tolerance from 1e-10 to 1e-3).
3. **The intersector.** `IntCurve_IntPolyPolyGen::findIntersect` meets the
   two curves' polygons in a zone of tangency (the polygons within their
   deflections of each other) and intersects again on the zone with more
   samples, at most `NBITER_MAX_POLYGON` (10) times. The outline (a cubic
   B-spline of 11 poles) is sampled by its poles, not its length: its
   polygon over the zone grew from 17 to 173 segments, about 6 mm each,
   and was still 0.128 off its curve after the tenth refinement, more than
   the 0.1 between the curves. At the cap the zone was returned as a
   segment without looking at the curves. (On the other edges of the
   contact the zone vanished after four or five refinements.)

The patch looks at the curves of such a zone before it is returned
(`zoneCurvesApart`): each curve is sampled along the zone and a tenth of
it beyond each end, within the domains the intersection was asked for (as
many samples as the finer polygon has segments, 32 to 4096; 2817 here),
and projected onto the other within its zone and a quarter beyond; when
every pair is farther apart than the tolerance and the first curve stays
on one side of the second (a pair whose foot is at the end of its range,
past the other curve's end, tells no side), the curves neither touch nor
cross in or beside the zone and it is dropped. Where any pair comes
within the tolerance, or the side changes, the zone is a segment or point
as before, and zones the refinements resolved are not looked at. The
fillet is not changed. A first version looked only within the zone: the
plate's outline against its offset by -0.1 moved 0.2 across, which meets
the outline just past the ends of its zone (the zone 0.024 apart at its
nearest), lost its segment; the intersector does not find those
crossings either way, but the pair was reported before and still is.

The intersector alone, on the outline as a 2D curve: against its offsets
by 0.1 and -0.1 (Geom2d_OffsetCurve) it gave segments before (one and
two) and gives nothing now; against the -0.1 offset moved 0.2 across,
itself and an overlapping piece of itself it gives what it gave before.
Against the -0.1 offset turned 1e-4 rad about the origin (apart, 0.058 at
the nearest) it gave two segments and gives one: the other zone runs to
the closed outline's ends, where a projection onto the far end looks
like a change of side, and is kept as before.

| Case | Before | With the patch |
|---|---|---|
| stadium, the inner edges alone 0.1 | valid | valid, the same |
| spline plate, the notch 1e-4 from the closing point (q10) | one solid, not valid | one valid solid; along the rim the un-notched hollow's inner loop rounded |
| spline plate, the notch 3 mm from it (q3) | one solid, not valid | one valid solid; near the notch the full round less the outer rounding's take, along the rim the un-notched inner loop |
| spline plate, the notch 20 mm from it (q20) | one solid, not valid | as q3 |
| un-notched spline plate, the inner loop 0.1 | not valid | valid |

At q10 the notch has no reference in boxes about it: the full round there
needs patch 4171 (above; not in the chain this patch was built on), and a
box or a cylinder about the notch shares no solid with the hollow itself
in OCCT's common there (as the notched plate's own commons with the small
boxes of patch 4066's case). Patch 4171's case uses the two boxes of lab
case 4044 beside the notch instead, which do not cross the side's 1e-4
sliver; geometry.port.4180 compares q10's inner rounding in those two
boxes with the full round less the outer rounding's take (mitcad#4230),
and so does the lab case's q10 "notch" row: on the chain with 4171 they
agree to 3e-8 in both boxes. That is the identity patch 4171's case checks on the hand-built hollow
(the full round as each rounding's take), so the two agree where both
run.

## Reports and tests

- geometry.port.4043 (geometry/tests/port/p4043-rim-full-round-parting-round-a-notch.cpp,
  OCCT alone): the stadium's rim and the spline plate's rim with the notch
  3 and 20 mm from the closing point, rounded 0.1 on both chains as MitCad
  builds it: one valid solid each, near the notch the walls less each
  rounding's take, along the rim the un-notched hollow's full round; the
  un-notched stadium's two loops: one valid solid, the walls less each
  loop's take.
- The lab case `4043-rim-full-round-parting-round-a-notch` (the same
  bodies with DRAW's `mitcadblend`).
- geometry.port.4171 (geometry/tests/port/p4171-rim-full-round-at-the-closing-point.cpp,
  OCCT alone): the spline plate's rim with the notch 1e-4 from the closing
  point, hollowed by hand and by the offset, rounded 0.1 on both chains as
  MitCad builds it: one valid solid each with no more self-interferences
  than the hollow, along the rim the un-notched hollow's full round, by
  the notch the walls less each rounding's take (by hand) and the
  hand-built result (by the offset).
- The lab case `4171-rim-full-round-stripes-part-at-other-points` (the same
  bodies, and the notch 3 mm away, with `mitcadblend`).
- geometry.port.4180 (geometry/tests/port/p4180-rim-inner-rounding-alone-round-a-notch.cpp,
  OCCT alone): the stadium's rim and the spline plate's rim with the notch
  1e-4, 3 and 20 mm from the closing point, the inner edges alone rounded
  0.1 as MitCad builds it: one valid solid each, the top's curves of
  different wires apart for the 2D intersector; near the notch the full
  round less the outer rounding's take (at 1e-4 in patch 4171's two boxes
  beside the notch), for the stadium in the whole too; along the spline
  plate's rim the un-notched hollow's inner loop rounded 0.1.
- The lab case `4180-rim-inner-rounding-alone-round-a-notch` (the same
  bodies with DRAW's `mitcadblend`; at 1e-4 the same two boxes beside the
  notch).
