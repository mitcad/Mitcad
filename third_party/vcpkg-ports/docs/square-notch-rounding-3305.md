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
| square notch, variable radius (from R at each edge's ends to 2 R at its middle) | block of 4 by 3 by 2, notch of 0.36 (walls 0.18), 0.21 to 0.42 | the corner at a reflex vertex of the notch (PerformTwoCornerbyInter): the two roundings' contacts on the top do not meet ("failed intersection of tangency lines on common face"); the side wall's rounding must run on past its edge's end by about its radius, and its law (0.21 to 0.42 within 0.09) is carried on there. One reflex corner is then built another way, the other fails ("the corner's computation gives no result"). With 0.21 to 0.3 it builds. | wrong: the corner needs the rounding's radius at its end, not the law run on (solved for the blocks by 3425, [square-notch-variable-radius-3425.md](square-notch-variable-radius-3425.md), which also lets the walk past the vertex leave the 0.18 wall; the cylinder items have another first deviation there) |
| square notch on a hollowed body (the notch cut through a wall into the inner void) | block of 60 by 40 by 25 hollowed to 2.4 (an inner box), notch of 4.8, 12.5 deep | the notch's back wall above the opening into the void is 2.4 high, the top behind it 2.4 thick: 2.3 builds (one valid solid); 2.8 fails at the notch's reflex corner (Corner_Two), the corner's computation stopped by a caught segmentation fault. A rounding of 2.8 would run through the top into the void. | right (though reached through a caught crash) |
| square notch, chamfer | the spline outline with a notch of 150, chamfered 128 across the top and 64 down | none in OCCT alone: the chamfer builds (one valid solid) on the current chain, as do 70 and 75 across (3305 does not touch chamfers: its test is for fillets of constant radius); on the block with 2.8 across walls of 2.4 too | not reproduced; MitCad's own run decides (the refusals date from before ports 3163 to 3056) |
| chamfer across a hole beside the edge | the outline of 30, a hole of 3.2 whose rim is about 1 from the outline, chamfered 1.5 across, 0.75 down | where the bevel's contact on the top reaches the hole's rim, the walk turns to its form for a contact rolling on an edge; for chamfers that form is not implemented (ChFi3d_ChBuilder::PerformSurf: "PerformSurf Not Implemented"). A symmetric 1 builds; a rounding of 2 builds there (the hole pierces it). | wrong: the hole would pierce the bevel; solved by [3426](chamfers.md#3426-chfi3d-chamfer-across-a-hole-beside-its-edge) (the rounding rolls on the rim) |
| chamfer of a sphere cap's rim and a notch beside the seam | sphere of 25 cut at z = 15, notch of 2.4, chamfered 4 across, 2 down | the corner of the rim's and the notch's bevels at the notch's vertex 0.0013 past the seam (Corner_Two) fails; with the notch turned away it builds | wrong: the seam-split stripe of mitcad#3304; on the chain with 3304 it builds (412.257, as with the notch away; [3304](fillet-rim-beside-a-seam-3304.md#the-items-left-after-the-first-merge)) |
| "distance too large": a cone's rim and a notch beside the seam | cone of 25 to 10 over 50, notch of 2.4, chamfered 2 across, 1 down | the same with the notch turned away: not the seam. The notch's arc alone fails once the width across the top reaches the notch's radius (1.1 builds, 1.2 fails, symmetric too; 0.6 across and 1.2 down builds): ChFi3d_PerformElSpine is asked for the guide piece from -0.0109 to -0.0226, its start after its end, and Geom_BSplineCurve::Segment refuses it. The rim alone fails at its end corners at the notch with 1.2 and gives an invalid solid with 2. | wrong: the bevels exist (a mitred corner of two cones); the reversed guide solved by [3427](chamfer-cone-rim-and-round-notch-3427.md), the notch beside the seam and the rim alone not |
| "cannot join roundings at a vertex": a torus's rims and a notch beside its seam | half torus of 1.8 by 0.6, notch of 0.14 0.0001 from the seam, rounded 0.084 | the walk of the outer rim's rounding fails (Failure_Walk); with the notch turned away it builds. The items with a sphere, a neck or a sweep at the seam besides ("an edge met twice" in PerformMoreThreeCorner) were not traced apart: their notch is 1e-5 from the same seam. | wrong: the torus seam of mitcad#3304; still failing on the chain with 3304 ([3304](fillet-rim-beside-a-seam-3304.md#the-items-left-after-the-first-merge)) |

## The two groups left untraced (mitcad#3428)

mitcad#3428 took up the two groups this doc left without a cause in MitCad:
the round notches beside a cone's or spline's seam, rounded, and the
square notches chamfered. The stress run that refused them
(2026-12-01) predates port patches 3163, 3165, 3056, 3304, 3305, 3171 and
3172. The round-notch group's cause comes from the traces of 3172 and 3304
on the same set-ups and from comparing the items, not from a new trace on
these bodies. The square-notch chamfer was refused again on dev (the
bundle check of its narrow test) and traced in the OCCT lab on MitCad's own
outline.

### Round notch beside a cone's or spline's seam, rounded

The items: cone frusta (top of 1, 2 or 800 across) and spline outlines
(2 mm across, extruded 2) with a round notch centred on the top's rim, its
near side 1e-4, 2e-5 or 1e-5 from the side's seam (the cone's seam line at
+X, the outline's closing point), and the top's outer loop rounded. The
items were S1693, S2095, S4060, S4353, S7588, S8416 and S9529 (cones) and
S0175 and S5862 (outlines). Some of them were also hollowed, split or
given a threaded boss. The rounding is wider than the notch's radius in most
of them (0.07 for 0.06, 0.14 for 0.12, 0.17 for 0.145, 56 for 48), but not
in S2095 and S9529 (0.1 for 0.12), which are refused alike.

The rim's topology there is the one 3172 traced on the 1 mm plate, in
[its notch at the closing point](notched-plate-rim-and-cap-3172.md#the-notch-at-the-closing-point).
The rim (a closed edge whose vertex lies on the side's seam) is cut by the
notch into two edges: the long one from the notch's far vertex round to
the seam, and one of 1e-4 (or 1e-5) from the seam to the notch's near
wall. The walk from the far vertex ends on the seam. The last piece over
the seam to the notch's wall is shorter than any step: its walk makes one
point and stops. With 2e-5 the corner at the notch's near vertex then
fails ("Failed to get p-curve of edge"); with 1e-4 the path fails
(ChFiDS_WalkingFailure). 3172 found this alike with radii smaller than the
notch and on the chain with 3304 and 3305. The cone's seam is a line, as
the cylinder's: 3304's trace of cylinders found the constant rounding
beside the seam building on cylinders of 20 (notch 2.4, rounded 2.8) and
of 1.5 (0.18, 0.21), and failing on one of 0.5 with a notch of 0.06
rounded 0.07. That is the top of S1693 and S4353.

- First deviation (named, not re-traced here): the walk of the rim's last
  piece, from the seam to the notch's near wall, shorter than a step. The
  rounding's width over the notch is not what refuses them, as the items
  rounded narrower than the notch fail alike.
- Refusal: wrong. The rounding exists: the same loop with the notch turned
  away from the seam builds (3172's plate with its notch far from the
  closing point; 3304's larger cylinders). What is needed is the one 3172
  names: a last piece shorter than a step, from a seam to the face's
  boundary at the spine's end, taken as one section (the walk's end at the
  seam carried on to the notch's wall), so that the stripe ends at the
  notch's vertex and its corner is built there. Filed as mitcad#3433.
  Traced there for the cones (port patch 3433,
  [fillet-rim-sliver-beside-a-seam-3433.md](fillet-rim-sliver-beside-a-seam-3433.md)):
  the rim's rounding is a torus up to the seam and a torus of its own past
  it, and the first wrong point is the end corner taking the contacts'
  crossing round that piece's period; the torus is now carried across the
  seam and the cone items build. The spline outlines remain as traced for
  mitcad#3443.
- The cylinder item of the same message (S4639, a variable radius, the
  notch over the seam by 1e-5) is 3304's untraced variable rounding of a
  notched cylinder rim, not this group.

### Square notch, chamfered

The items (S8968, S1120, S1595, S3224, S3780, S4659, S5103, S8668, S9026):
the spline outlines of 1200, 500 and 30 with a square notch centred on the
rim at +Y, far from the closing point at +X. The top's loop is chamfered
wider across the top than the notch's side walls are long (128 over walls
of 75, 0.4 over 0.24, 3.2 over 1.9). The refusal was OCCT's: the chamfer
maker is not done ("the distance may be too large", dressup.cpp's bevel);
"wider than the face" is only MitCad's reading of that failure. MitCad's call
differs from the lab's `mitcadchamf` only by the stops at turns, and every
edge of the loop is selected, so no contour stops there. MitCad's body
differs: its outline is the solver's clamped B-spline closing at +X, while
3305's lab used DRAW's interpolated outline.

On dev MitCad still refuses S8968 (128 across, 64 down, over side walls
75.97 long). In the OCCT lab, on MitCad's own outline (the solver's poles,
as 2979's lab cases rebuild it; its curve matches MitCad's body's bounding
box), `mitcadchamf` fails the same way. Widths of 76, 80 and 90 across
build, though they are past the walls too; 100, 110 and 128 fail. With the
notch at -Y, or on DRAW's interpolated outline, 128 builds. MitCad's 1 mm
plate outline with its notch of 0.48 (S1120, S3224) builds with
0.4 x 0.2. Lab case `3428-square-notch-chamfer-on-mitcad-outline`.

- Where it stops: the corner at the notch's -x vertex, where the -x side
  wall meets the rim (Corner_Two, two bevels, three edges). In
  `PerformTwoCornerbyInter` the two bevels' contacts on the top do not
  cross ("failed intersection of tangency lines on common face"). 3163's
  route at a face beyond (`ChFi3d_ChBuilder::PerformTwoCorner`) gets no cut
  pieces. The +x corner builds.
- First deviation: the rim's stripe, already as walked (before any join or
  corner). Its first piece runs from the -x vertex to the closing point. The
  walk starts at spine 0 with its contact on the top at (-78.08, 593.01),
  inside the face. The stored piece, though, has its first point on the
  top at (1163.42, -127.37) "on an edge" (the rim near the closing point,
  about 1300 mm away), its spine start moved to -1696.32. Its contact on
  the top holds only the last 143 (one bevel width) before the closing
  point: 4550.96 to 4693.91, against 0 to 4693.91 on the side. The side
  wall's bevel meets the rim's contact on the top at about (-203, 597),
  outside that range. With 90 the piece starts at 0 on both faces (its
  first point on the top (-77.17, 630.99), on no edge).
- The change is made in `ChFi3d_Builder::ComputeData`'s handling of the
  walked piece's first end (the walk run backwards from the spine's start).
  The guide there runs from -1723.84 to 9351.74 for a spine of 0 to 6249.54:
  extended past both ends round the closed outline, it overlaps itself.
  mitcad#3482 found the line: at the vertex the side contact leaves into
  the notch's wall, so the walk runs on back along that extension until
  the contact on the top reaches an edge too. From 100 across it reached
  the rim, the spine's own first edge, near the closing point, and the
  start was kept there; with 90 it reached no edge, and the line was cut
  back to the vertex.
- Refusal: wrong. The bevels exist (90 builds on the same body; 128 builds
  on DRAW's outline and with the notch elsewhere). Fixed by port patch 3482
  ([chamfers.md](chamfers.md#3482-a-walk-past-the-spines-end-round-a-closed-outline)):
  a contact reaching the spine's own edge past the spine's end is taken as
  reaching no edge, and 100, 110 and 128 build.

The narrow test cli.chamfer_square_notch_spline_past_its_walls checks what
builds on MitCad's own body: S8968's outline chamfered as the corpus does,
128 x 64 (over walls of 75.97; 90 x 45 before mitcad#3482), and S1120's
plate 0.4 x 0.2 (over walls of 0.24). Each must be ok, one body. The volume
taken is about the bevel's triangle swept round the rim: the triangle's
area times the rim's length less 2 pi times the triangle's centroid's
distance from the rim, about 25.1e6 and 84.15 mm3. The large one is checked
within 1e-4 against what the same chamfer takes in OCCT alone on the same
outline (25747104.2), the plate within what the notch's corners change.
S4659 and S9026 also have the holes of the
"chamfer across a hole beside the edge" row above, whose bevel the hole
pierces; they are refused by that cause whatever the notch does.
