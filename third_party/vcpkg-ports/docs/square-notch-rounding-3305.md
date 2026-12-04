<!-- SPDX-License-Identifier: MIT -->
# A square notch rounded past its walls, and the stress groups traced with it (3305)

mitcad#3305, follow-up of mitcad#3165: the stress corpus' fillet and chamfer
refusal groups that #3165 named only from their shapes. Back to the
[port's README](../README.md).

## Overview

- **3305** makes 0700's "stripes under another's ball" test also require
  that the ball's other contact lies inside its contact on that face. A
  square notch centred on a top's edge, its side walls shorter than the
  radius, lost its three roundings to that test and the rest failed;
  each edge is rounded now, the notch's corners mitred.
- The other groups are traced to their first deviation below; none of them
  is changed here.

## The square notch

The stress items: a block, a cylinder or an extruded closed spline, a
square notch cut with its centre on the top's outer edge (so the notch's
side walls are half its width long), and the top's outer loop rounded with
the notch's three edges, the radius somewhat larger than the side walls
(2.8 for walls of 2.4, 0.21 for 0.18, 110 for 95, 90 for 75). On dev they
were refused as "the rounding ... and the rounding of another edge
intersect each other" (blocks), "wider than the face" or as an open shell
(splines, refused at once since mitcad#3038).

In the OCCT lab (DRAW's mitcadblend, a block of 60 by 40 by 25 with a notch
of 4.8 by 4.8, 12.5 deep): every radius up to 2.4, the side walls' length,
built; every radius above failed with "StripeEdgeInter : fillets have too
big radiuses", between the rounding of the block's -x edge and that of the
front edge's +x piece, edges 30 mm apart.

The stripes before and after JoinOverNarrowFaces (port patch 0700):

- Walked, each front piece's analytic piece has its contact on the top run
  on to the ends of the face (x from -30 to 30 at y = 17.2), and its
  contact on the front face end at the notch's side wall (x from 2.4 to 30).
- JoinOverNarrowFaces' first loop dropped the notch's three stripes (the
  side walls' and the back wall's edges): every point of their edges lies
  within the front piece's contact on the top, on the side toward the
  other contact and not past the front face's plane (edgesUnderBlend,
  patches 0700, 1060, 1726). But over the notch the ball touches no front
  face: the piece's contact there ends at the notch's walls, and no ball
  rolls over the notch.
- The join over the notch that would have made one blend of the two front
  pieces (0700's pairs, 2970's one stripe round a loop) never came: no
  face of a square notch holds both of its vertices (three walls), so no
  narrow face was found between them.
- Each front piece then ended alone at the notch (Corner_End), with its
  contact on the top still running over the notch to the block's far end,
  and crossed the -x rounding's contact there.

The first deviation is the drop. With the notch's stripes kept (a lab
switch first, then the patch), the corners at the notch's four vertices
are the usual two-blend corners, as with a radius up to the walls'
length, and the block takes exactly the mitred rounding's volume: the
sections R^2 (1 - pi/4) times the edges' 204.8, less R^3 (5/3 - pi/2) at
each of the six convex corners (the two roundings' overlap) and plus it at
each of the two reflex ones: 247.8534 with 2.4, 336.1534 with 2.8, 521.9513
with 3.5. The refusal of mitcad#3038 was wrong.

### 3305-chfi3d-under-anothers-ball-only-inside-its-other-contact

edgesUnderBlend (ChFi3d_Builder_Trim.cxx): a point counts as under the
blend only where the ball through it has its other contact inside that
contact's range on its line (or at a junction of two pieces), not at or
past its end (within 10 Precision::Confusion). A blend whose piece rolls
over a narrow face has its other contact running on past that face, and
still drops the stripes under it; where two ends are joined over a narrow
face (0700's pairs, 2970's one stripe round a loop), the join drops the
stripes between the two vertices itself. Where the other contact ends at
the notch and no join comes, the notch's edges keep their roundings.
The same test serves PierceBlends (a narrow face poking through a blend),
for fillets of constant radius only; chamfers are not touched.

In the lab (OCCT alone, mitcadblend): the block above with 2.4, 2.8 and
3.5, and the stress items' other block sizes (2400 by 1600 by 1000, notch
190, rounded 110; 1000 by 200 by 1, notch 0.48, rounded 0.28; 4 by 3 by 2,
notch 0.36, rounded 0.21): each one valid solid taking the mitred
rounding's volume within 2e-8 of it. Without the patch every radius over
the walls' length fails. OCCT's blend (plain BRepFilletAPI_MakeFillet) on
the block gives the same.

The stress items' spline outlines (1200 by 720 and 880 extruded 1000 with
a notch of 150, rounded 70 and 90; the outline of 30 with a notch of 3.8,
rounded 1.8 and 2.2; the outline of 2 with a notch of 0.29, rounded 0.14
and 0.17) build in OCCT alone with and without the patch, each one valid
solid: there the front edge is one piece round the loop, as in 2970's
case. DRAW's interpolated outline is not MitCad's fitted spline (the
notched body's volume differs by 6e-5), and on MitCad's own body the
patch matters: mitcad#3038's refusal test of the outline with a notch of
150 rounded 90 (an open shell refused at once) came out ok with the patch
in the bundle check, and is now cli.fillet_square_notch_spline_past_its_walls,
expecting the rounding: MitCad takes 11170595.17 from 3000630119.837
(the lab's outline 11015547 from its own body). The cylinder items of the group all have a
variable radius (below).

## The other groups

Each traced in the OCCT lab on the same bodies built in DRAW (DRAW's
interpolated spline for MitCad's fitted one), beside the seam and with the
notch turned 0.3 rad away from it where a seam is near.

| Group | Representative | First deviation | Refusal |
|---|---|---|---|
| square notch, variable radius (from R at each edge's ends to 2 R at its middle) | block of 4 by 3 by 2, notch of 0.36 (walls 0.18), 0.21 to 0.42 | the corner at a reflex vertex of the notch (PerformTwoCornerbyInter): the two roundings' contacts on the top do not meet ("failed intersection of tangency lines on common face"); the side wall's rounding must run on past its edge's end by about its radius, and its law (0.21 to 0.42 within 0.09) is carried on there. One reflex corner is then built another way, the other fails ("the corner's computation gives no result"). With 0.21 to 0.3 it builds. | wrong: the corner needs the rounding's radius at its end, not the law run on |
| square notch on a hollowed body (the notch cut through a wall into the inner void) | block of 60 by 40 by 25 hollowed to 2.4 (an inner box), notch of 4.8, 12.5 deep | the notch's back wall above the opening into the void is 2.4 high, the top behind it 2.4 thick: 2.3 builds (one valid solid); 2.8 fails at the notch's reflex corner (Corner_Two), the corner's computation stopped by a caught segmentation fault. A rounding of 2.8 would run through the top into the void. | right (though reached through a caught crash) |
| square notch, chamfer | the spline outline with a notch of 150, chamfered 128 across the top and 64 down | none in OCCT alone: the chamfer builds (one valid solid) on the current chain, as do 70 and 75 across (3305 does not touch chamfers: its test is for fillets of constant radius); on the block with 2.8 across walls of 2.4 too | not reproduced; MitCad's own run decides (the refusals date from before ports 3163 to 3056) |
| chamfer across a hole beside the edge | the outline of 30, a hole of 3.2 whose rim is about 1 from the outline, chamfered 1.5 across, 0.75 down | where the bevel's contact on the top reaches the hole's rim, the walk turns to its form for a contact rolling on an edge; for chamfers that form is not implemented (ChFi3d_ChBuilder::PerformSurf: "PerformSurf Not Implemented"). A symmetric 1 builds; a rounding of 2 builds there (the hole pierces it). | wrong: the hole would pierce the bevel |
| chamfer of a sphere cap's rim and a notch beside the seam | sphere of 25 cut at z = 15, notch of 2.4, chamfered 4 across, 2 down | the corner of the rim's and the notch's bevels at the notch's vertex 0.0013 past the seam (Corner_Two) fails; with the notch turned away it builds | wrong: the seam-split stripe of mitcad#3304 |
| "distance too large": a cone's rim and a notch beside the seam | cone of 25 to 10 over 50, notch of 2.4, chamfered 2 across, 1 down | the same with the notch turned away: not the seam. The notch's arc alone fails once the width across the top reaches the notch's radius (1.1 builds, 1.2 fails, symmetric too; 0.6 across and 1.2 down builds): ChFi3d_PerformElSpine is asked for the guide piece from -0.0109 to -0.0226, its start after its end, and Geom_BSplineCurve::Segment refuses it. The rim alone fails at its end corners at the notch with 1.2 and gives an invalid solid with 2. | wrong: the bevels exist (a mitred corner of two cones) |
| "cannot join roundings at a vertex": a torus's rims and a notch beside its seam | half torus of 1.8 by 0.6, notch of 0.14 0.0001 from the seam, rounded 0.084 | the walk of the outer rim's rounding fails (Failure_Walk); with the notch turned away it builds. The items with a sphere, a neck or a sweep at the seam besides ("an edge met twice" in PerformMoreThreeCorner) were not traced apart: their notch is 1e-5 from the same seam. | wrong: the torus seam of mitcad#3304 |
