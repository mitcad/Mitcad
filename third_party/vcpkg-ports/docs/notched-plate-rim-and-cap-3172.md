<!-- SPDX-License-Identifier: MIT -->
# A notched plate's top loop rounded, chamfered and hollowed (3172)

mitcad#3172, the stress corpus' items that fail at a rounding, chamfer or
hollow running into a small notch in a 1 mm spline plate's top edge
(follow-up of mitcad#3153). Back to the [port's README](../README.md).

## Overview

- **3172** fixes two faults that also fail with the notch far from the
  outline's closing point:
  - the rounding and the chamfer of the plate's top loop: the end of the
    rim's walk on the side face's seam was re-projected onto the rim's
    guide and taken a whole run of the rim on
    (`BRepBlend_Walking::CorrectExtremityOnOneRst`);
  - a thick solid whose removed face has a notch at its edge: the side
    face meets the removed face along two edges, and only one of them got
    its piece of the offset's section with the removed face
    (`BRepOffset_Inter3d::ContextIntByInt`).
- Not solved here, traced: the same items with the notch at the closing
  point (the corpus' own place), and the spline plate's hollow, which
  fails one step later (below).

## The case

A plate 1 mm thick of MitCad's outline through (500, 0), (379, 75.7),
(0, 90), (-379, 75.7), (-500, 0), (-329, -65.7), (0, -110), (329, -65.7) (a
clamped cubic B-spline closing at (500, 0), where the prism's side has its
seam). A notch 0.48 across and 0.5 deep (a cylinder of 0.24 from z = 0.5 to
1) centred on the outline. The corpus' items cut it 0.00002 or 0.0001 from
the closing point; traced here with it at (0, -110), where the ticket found
the same failures. Then:

| Item | Step | Notch at (0, -110), before | After |
|---|---|---|---|
| S0535, S5996 | top loop rounded 0.28 | the rim's rounding fails | one valid solid: the plate's rounding less the notch |
| S7772, S7922 | top loop chamfered 0.4 across, 0.2 down | the rim's chamfer fails | one valid solid; at the seam the plate's chamfer |
| S8631 | hollow 0.2 inward, the top removed | the offset fails | fails one step later (below) |

Every one of them builds on the plate without the notch. In the OCCT lab,
with the rim alone and with the notch's edge, with radii 0.2 to 0.4
(smaller and larger than the notch is deep), the rounding failed alike: the
cause is not the ball being wider than the notch.

## 3172: the rim's walk past the seam

### 3172-blend-walk-end-on-a-seam-and-offset-cap-split-by-a-notch

With the notch the top loop is three edges: the outline from one of the
notch's vertices round to the closing point, from there round to the
other vertex, and the notch's arc. The rim's two edges are one contour, its
spine 2104.07 long, and its guide runs on over the notch (0.48 wide) round
the rim again: a point of the rim lies on the guide once per run of
2104.65. The walk from the notch reached the side face's seam at the
closing point at 522.40 along the guide (the end point solved there, its
guide parameter right). `CorrectExtremityOnOneRst` (OCCT's own correction
at a vertex of the spine, OCC25701) then projected the seam's end onto the
whole guide and took the nearest point: 522.40 at 3e-13 and 2627.05 at
1e-14, the copy a run on by rounding. The walked line's last point had
guide parameter 2627.05 after 515.27; its approximation failed
("Geom_BSplineSurface: Weights values too small") and the stripe with it.

Now of projections equally near (within the 3d tolerance) the one nearest
the parameter the walk found is taken. Both pieces of the rim then walk
(0 to 522.40, 522.40 to 2104.07). With 0.28, wider than the notch is deep
(0.24), the rounding runs on over the notch as port patch 2970 builds it:
near the notch the result is the plate's rounding less the notch (the
volumes of the two in a box of 6 mm about the notch differ by nothing
either way), at the seam it is the plate's rounding. The chamfer (0.4
across, 0.2 down) builds too; at the seam it is the plate's chamfer. The
chamfer has no join over the notch (2970's join is a rounding's): the
notch's own edge is chamfered as well, its cone meeting the rim's
chamfer, which takes 0.0219 mm3 more than the plate's chamfer less the
notch.

## 3172: the removed face's section in two pieces

A thick solid (the Shell's walls inward, the top removed, sharp joins)
failed on a box 1000 x 600 x 10 with a square notch 4.8 wide at its top's
front edge, and with a round one; and on the spline plate with its notch.
The removed top keeps a part of itself, its ring between the body's outline
and the walls' inner faces, cut by the sections of the top with each
wall's offset. With the notch the front face meets the top along two edges,
one each side of the notch, and the section of the top with the front
face's offset is two pieces. `ContextIntByInt` intersects each pair of
faces once (`IsDone`, `SetDone`) and keeps the pieces connected to the
nearest one to the edge met first (`CheckIntersFF`): the piece on the
other side of the notch was never made. The top got no inner loop, the
walls' top edges stayed free, the unwinding dropped the walls as open, and
the offset failed ("the offset faces do not close up").

Now another edge of the top to the same face gets the pieces nearest to
it: of those found before (where they lie beside each of the face's edges
on the top), or else its own section, nearest to it, unless that is a
piece already stored (a circle split in two keeps its image as before). The
boxes hollow into one valid solid each, of the volume worked out by hand
(1251162.2400 and 1251120.8201 mm3), and so does a box plate 1 thick with
the plate's notch (0.2 walls, 1251.120820).

## Not solved

### The notch at the closing point

With the notch at the corpus' places (its side 0.00002 from the closing
point in S0535 and S7922, 0.0001 in S5996, S7772 and S8631) the rim is the
outline from the notch's far vertex the long way round to the closing
point, and a piece of 0.00002 (or 0.0001) from the closing point to the
near vertex. The walk from the far vertex ends on the side's seam at the
closing point, 0.00003 (or 0.0002) along the guide before the spine's end.
The piece from there over the seam to the notch's wall is shorter than any
step: its walk makes one point and stops on the notch's wall ("the walk
drags"). With 0.00002 that counts as a failure in the extension, the
stripe ends at the seam and the corner at the notch's vertex fails ("Failed
to get p-curve of edge", corner kind 5); with 0.0001 the path fails
(ChFiDS_WalkingFailure). Both alike with radii 0.2 to 0.4 (smaller than
the notch is deep too), and alike on the chain with port patches 3304 and
3305 (the end cut and corner across a stripe split at a seam, there 0.0014
past the spine's end). What is needed: a last piece shorter than a step,
from a seam to the face's boundary at the spine's end, taken as one
section (the walk's end at the seam carried on to the notch's wall), so
that the stripe ends at the notch's vertex and its corner is built there.

#### Traced further (mitcad#3443)

The rounding of 0.28 at both places, in the OCCT lab on the chain up to
port patch 3427:

1. The first wrong point is in `ChFi3d_Builder::ComputeData` (the walk
   between two faces), not in the walk itself. The last piece's first walk
   does reach the notch's wall: two sections with 0.00002 (guide 2104.07002
   to 2104.07005), three with 0.0001 (2104.06986, 2104.06996, 2104.07005),
   its contact on the side ending on the notch's vertical edge. Having fewer
   than four sections (`nbptmin`), the piece is walked again with steps a
   fifth of its length (0.000006 and 0.00004, the guide's tolerance a fifth
   of that). Every such step lands within the 3d tolerance (0.0001) of the
   notch's edge, classified on it, and the walk's first step places no point
   there (it takes only a point outside its face, port patch 1802's rule for
   the last first step); halved below the guide's tolerance, the walk ends
   with its start alone: "the walk drags". Tried in the lab: a piece from
   its start to a restriction whose contacts run no more than four times
   the 3d tolerance keeps the sections walked (four sections more than the
   tolerance apart do not fit on it). Both places then walk the piece and
   the rounding gives one solid, but an invalid one (its shell not closed,
   a corner patch reaching z = 1.49): not kept in the port.
2. The next point: port patch 2970's join of the stripe's two ends over the
   notch (`ChFi3d_Builder::JoinOverNarrowFaceFrom`) fails. Its guide is
   sampled from the ball centres of the other end's piece, here the sliver
   from the seam to the notch's wall, which gives no centres past the notch
   (fewer than four past the first end's). With the notch elsewhere that end
   piece is the rim from the seam to the notch.
3. Port patch 3304's merge of a short end piece with the piece before it
   across the seam (`ChFi3d_Builder::WalkedAcrossSeamAtEnd`), which would
   make the end piece a few widths long, does not apply, for two reasons:
   the end piece's stretch along the spine counts its run past the notch's
   wall (671 mm round the rim, the side's contact unclassified there, kept
   for the join), and the side's surface is the extrusion of a clamped
   B-spline, closed but not periodic, while the merge walks on the surface
   with its period centred away from the seam. Measured only up to where
   its contact on the side ends, the end piece qualifies (tried in the lab);
   the surface then stops it.

What is needed: the walk across the seam of a closed, non-periodic side
surface carried from the end of its parameter range to its start (as the
merge does by the period on a periodic surface) in the merge and in the
join's walk and its classification of the contact against the side, and
the join's guide sampled from the end piece and the piece before it.

### The spline plate's hollow

With 3172 the top's section with the side's offset is found on both sides
of the notch, but on the spline plate the two pieces meet at the side's
seam, one connected section, and the offset still fails: the top's inner
loop and the side's offset face are not built (the side's offset stays the
enlarged face, its edges at z = -1 and 2), and the unwinding drops them.
The same failure shows on a disc plate (a cylinder's side) with the notch
0.06 from its seam, while away from the seam the disc hollows. Not traced
further: the loops of the removed top and the side's offset at the seam
(`BRepOffset_MakeLoops::BuildOnContext`).

#### Traced further (mitcad#3443)

With the notch at the corpus' place (0.0001 from the closing point, walls
0.2 inward, the top removed) the top has three edges: the long outline
edge, the 0.0001 edge from the closing point to the notch, and the notch's
arc. `BRepOffset_Inter3d::ContextIntByInt` gives each its image on the top:
the long edge the side offset's section from its seam (the seam's offset
point at (499.80, -0.02)) round to the seam; the short edge a piece from
that seam point to y = 0.085; the arc the notch's offset (a circle of 0.44),
which crosses the offset outline at y = -0.166 and 0.643. The side offset's
seam point lies inside the notch's offset, between the two crossings: the
short edge's image lies wholly inside the cut-out, and the side's offset
face changes its topology (its seam no longer reaches the top; it ends at
the notch floor's offset, z = 0.3, and the face's top runs from one crossing
round to the other and down the offset notch walls). The offset keeps the
input's topology, each edge with an image on the top, and the top's inner
loop is not built. What would be needed: an image of a top edge that lies
wholly inside another face's offset dropped (an edge vanishing, as the
offset does for faces beside a removed face, mitcad#2433 and mitcad#2698),
and the side offset's seam limited at the floor's offset. Not retraced with
the notch at (0, -110).

## The chamfer at the notch (mitcad#3443)

mitcad#3172 asked which is right: the chamfer of the top loop (0.4 across,
0.2 down) also bevels the notch's own edge (0.0219 mm3 more than the
plate's chamfer less the notch), while the rounding runs on over the notch.
The notch reaches 0.24 in from the outline, so its edge on the top lies
wholly within what the rim's chamfer takes away, as it does under the
rounding: the right result is the plate's chamfer less the notch, the
notch's edge consumed and its walls cut by the chamfer. Making the chamfer
match needs port patch 2970's join over the notch for chamfers:
`ChFi3d_Builder::JoinOverNarrowFaces` takes only roundings of constant
radius (its ends must be of a `ChFiDS_FilSpine` of constant radius). Not
done yet.

## Tests

- geometry.port.3172 (geometry/tests/port/p3172-notched-plate-rim-and-cap.cpp,
  OCCT alone): the rounding and the chamfer of the plate's top loop, the
  boxes hollowed.
- cli.notched_plate_top_loop_dressups (tools/cli/tests): MitCad's Fillet
  and Chamfer of the plate's top face's loop with the notch at (0, -110).
