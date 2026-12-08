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
- **3443** (mitcad#3443) fixes the spline plate's hollow with the notch at
  the corpus' place beside the closing point: the floor's section on the
  side's offset runs across the closed side's seam, and was trimmed the
  wrong way round the plate, its pieces then dropped as of no size and
  found again as a copy (`TrimEdge`, `BRepAlgo_Loop::CutEdge`,
  `BRepOffset_Inter3d::ConnexIntByArc`; [below](#3443-the-hollow-with-the-notch-beside-the-sides-seam)).
  The rounding and the chamfer at the closing point are mitcad#3433's.
- **3576** (mitcad#3576) fixes the plate's closed hollow (S0705, after
  its draft) with the notch beside the closing point: the short top edge's
  image turned over onto the long one's inside the notch walls' offset,
  and the merge of such pieces (port patch 2800) took periodic curves only
  (`MergeOverlappingPiecesOfPeriodicCurves`;
  [below](#3576-the-closed-hollow-with-the-notch-beside-the-sides-seam)).
  The chamfer at the notch is the plate's chamfer less the notch since port
  patch 3426, and S9605's refusal is traced
  ([below](#the-other-stress-items-of-the-plate-mitcad3443)).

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
| S8631 | hollow 0.2 inward, the top removed | the offset fails | fails one step later (below); with 3443, at the corpus' place, one valid solid |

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
loop is not built. (Retraced in mitcad#3443's second round: the short
edge's image is harmless, a hanging edge the loops drop; the first wrong
point is the floor's section on the side, and the cap's inner loop and the
side's face are built once that is right:
[below](#3443-the-hollow-with-the-notch-beside-the-sides-seam).)

## 3443: the hollow with the notch beside the side's seam

### 3443-brepoffset-section-across-a-closed-sides-seam-beside-a-notch

The stress corpus' S8631: the notch's axis 0.24 along the outline from the
closing point, its near side 0.0001 from it; walls 0.2 inward, sharp joins,
the top removed. Traced in the OCCT lab with the offset's intermediate
faces dumped. The offset of the notch's floor (the plane z = 0.3) cuts the
side's offset all round: one edge closed in one vertex at the side
offset's seam point (499.80, -0.02), on a closed B-spline that is not
periodic (the side is the extrusion of the clamped outline). Its crossings
with the offsets of the notch's walls lie at y = -0.171 and 0.602, and the
seam point between them, so the floor's own stretch of it, 0.78 long, runs
across the curve's origin. Three faults, each hiding the next:

1. `TrimEdge` (BRepOffset_MakeOffset.cxx) trimmed the image of the floor's
   edge on the side between its two crossings by parameter, which on this
   curve is the rest of the section, 2102.5 mm round the whole plate. The
   side's offset face was then closed along it, the band below the floor's
   offset only. Port patch 2050 trims an edge running all round a periodic
   curve over the edges it is the image of (`TrimOverOrigins`), in two
   pieces where that run crosses the origin; an edge closed in one vertex
   all along a closed curve that is not periodic now takes the same way:
   its range is its period, and its own vertex, at the origin, is where
   the two pieces meet (0.626 and 0.152 long).
2. `BRepAlgo_Loop::CutEdge` removes a piece whose ends lie within 0.001 of
   each other in the face's parameters as of no size. The side's
   parameter runs 0 to 1 round 2104 mm: the two pieces span 3e-4 and 7e-5
   of it, and the side's loops lost them (the side was left the enlarged
   face). A piece is now of no size only where it is also that small in
   space (degenerated edges, and edges without a 3d curve, as before).
3. `BRepOffset_Inter3d::ConnexIntByArc` intersects the offsets of faces
   again once their faces are built, in an Inter3d of its own that does
   not know the first intersection. The floor's and the side's offsets
   gave the 0.626 piece again, whole, and it was stored beside the first:
   the two faces were rebuilt, the side with the copy and the floor with
   the original, and the shell did not close. A section lying wholly on
   edges already stored on both faces is no longer stored again (patch
   3172's `sectionStoredOn`).

The hollow is then one valid solid, the same as the walls built by hand
(the notched plate less the cavity: the outline offset 0.2 inward from
z = 0.2 up, less a cylinder of 0.44 about the notch's axis from z = 0.3 up)
to 1e-6 in boxes 10 across at the notch, at each fitted point and on the
floor. (The plate's own volume integrates poorly: four ways of taking it
gave 21257 to 51608 mm3 for the same walls.)

mitcad#3442 (the top offset beside the seam of the same plate) extends
`TrimOverOrigins` to closed curves too; its lab case
3442-offset-top-beside-a-closed-sides-seam builds with this patch alone
(the hole 1e-3 from the seam: one valid solid, before none). Where both
patches are in the chain they meet in `TrimOverOrigins` and `TrimEdge`:
this one's own part there is the edge's closed vertex added to the
vertices the run is taken between (no vertex of the trim lies at the
origin here, so the run across it could not be split there).

Of the lab's shared set, apart from 3442's case, two offsets that gave
wrong bodies give none: 2457's spindle torus with one face moved (bodies of
no volume, valid by the check) and 2800's rib past the seam moved inward
(an invalid body).

## 3576: the closed hollow with the notch beside the side's seam

### 3576-brepoffset-edge-image-vanishing-inside-a-notchs-offset

The stress corpus' S0705: the plate with the notch beside the closing
point (its near side 0.00001 from it), the side drafted 3 degrees, then
hollowed closed, walls 0.24 inside: MitCad's Shell takes the body's offset
by -0.24 (sharp joins) out of the body, and that offset was not done. The
plate undrafted fails alike, and so does the notch at S8631's place (0.0001
from the closing point). Traced in the OCCT lab with the offset faces'
edges and loops dumped (after the 2D intersections and after
`BRepOffset_MakeLoops::Build`):

- The side's offset got eight edges: the bottom's section (closed, from the
  seam point at y = -0.024), the seam's image from z = 0.24 to 0.76, the
  floor's section in two pieces meeting at the seam (port patch 3443), the
  sections with the notch walls' offsets at y = -0.199 and 0.620 (vertical,
  z = 0.26 to 0.76), and the images of the top's two outline edges: the
  long one from the crossing at 0.620 round the plate to the seam point
  (2102.39 of the section's 2103.04), the short one (0.176) from the seam
  point back to the crossing at -0.199, over the long one's last piece.
- The top's offset got the long and short images and the notch's arc
  (0.99, from -0.199 to 0.620). Its loops built no face; the side's face was
  built round the doubled piece; the unwinding dropped the shell.

The short edge (0.00001 or 0.0001, from the closing point to the notch)
vanishes in the offset: its vertices' images, the seam point and the
crossing at -0.199, lie the other way round along the section, its image
turned over onto the long edge's. Port patch 2800 merges exactly such
pieces in `TrimEdges` (`MergeOverlappingPiecesOfPeriodicCurves`: two trimmed
pieces of one curve that share an end and overlap, the far end of one
inside the other, are one arc between their far ends), but took periodic
curves only (the section here is a closed B-spline that is not periodic)
and kept the shorter piece, the one that holds the other's far end in
2800's case (here the longer one does). Now a closed curve that is not
periodic is taken too (its range as its period; no piece runs across its
origin, so the overlap is one range, measured in space as its parameter is
not its length), and the piece kept is the one that holds the other's far
end: the shorter one where both do, as before, else the longer one. The
long edge's image ends at the crossing at -0.199 and the short one's leaves
the faces; the seam's image above the floor's offset and the closing
point's image are left hanging, and the side's loops drop them.

The offset is then one valid solid of five faces at both places, undrafted
and drafted 3 degrees either way, the same as the cavity built by hand
(the plate without the notch, drafted alike, offset by -0.24, less a
cylinder of 0.48 about the notch's axis from z = 0.26 up) to 1e-6 in boxes
10 across round the outline, undrafted at the notch too, its faces 0.24
from the body's (drafted outward 0.2399996), and the body less it (the
closed hollow) is one valid solid. (Drafted, the booleans of the plain
plate's cavity with a box at its seam are not reliable in DRAW: the box's
common with that valid solid came out empty, so there the faces' distance
is the check.) Of the lab's shared set (142 cases) no other case differs,
2800's own case among them. OCCT's offset group: nothing fixed or broken.
Without the patch the offset fails at both places, drafted or not.

## The chamfer at the notch (mitcad#3443)

mitcad#3172 asked which is right: the chamfer of the top loop (0.4 across,
0.2 down) also bevels the notch's own edge (0.0219 mm3 more than the
plate's chamfer less the notch), while the rounding runs on over the notch.
The notch reaches 0.24 in from the outline, so its edge on the top lies
wholly within what the rim's chamfer takes away, as it does under the
rounding: the right result is the plate's chamfer less the notch, the
notch's edge consumed and its walls cut by the chamfer. Making the chamfer
match needed port patch 2970's join over the notch for chamfers:
`ChFi3d_Builder::JoinOverNarrowFaces` took only roundings of constant
radius.

Done by port patch 3426 (mitcad#3426, the join takes classic chamfers of
one kind and size too: `blendSize`, `sameBlend`), checked in mitcad#3576:
the lab's case 3172-notched-plate-rim-and-hollow, on every chain with 3426,
gives the chamfered plate with the notch at (0, -110) the same as the
plate's chamfer less the notch in a box of 6 mm about the notch, 0.000000
both ways (chains before 3426: 0.021903 more, the notch's edge chamfered),
and at the seam the plate's chamfer. cli.notched_plate_top_loop_dressups
now holds MitCad's Chamfer to the plate chamfered first and notched after
within 6e-8 of the volume (0.0096 mm3, below the 0.022 of the notch's own
edge's chamfer).

## The other stress items of the plate (mitcad#3443)

Rebuilt in DRAW from the plate's points, on the chain with 3443:

- S8631, after its hollow: the hollow's top loop (the outline and the
  notch's edge at z = 1, the outer loop of the walls' top) rounded 0.1
  fails. That loop again has the 0.0001 edge from the closing point to the
  notch, the rounding's fault at the closing point (above), which
  mitcad#3433 takes on.
- S0705: the side drafted 3 degrees (the notch's axis off the closing
  point by its radius, at (499.97445, 0.23864)) is one valid solid (port
  patch 3171). Its closed hollow, 0.24 inside (MitCad takes the body's
  offset by -0.24 out of the body), fails; the notched plate undrafted
  fails the same way. First wrong point: the top's offset (z = 0.76) cuts
  the side's offset in a closed section from its seam point; the long top
  edge's image there is trimmed from the notch walls' crossing at
  y = 0.620 the long way round to the seam point (-0.024), past the other
  crossing at y = -0.199, and the short top edge (0.0001, from the closing
  point to the notch) has as its image the piece from the seam point to
  that crossing, wholly inside the notch walls' offset (a cylinder of
  0.48). The two coincide between the seam point and the crossing, and the
  top's and the side's offset faces are built with that piece (the side's
  face up to the top's offset over the notch). What is needed: the short
  edge's image dropped as an edge that vanishes inside another face's
  offset, and the long edge's image ended at the notch wall's crossing.
  Done by port patch 3576
  ([below](#3576-the-closed-hollow-with-the-notch-beside-the-sides-seam)).
- S6718 (the top offset 0.4 with the hole 0.00001 from the seam) is
  mitcad#3442's; that ticket's lab case builds with this patch for the
  hole 0.001 from the seam (above), and its notes find the hole 0.00001
  from the seam merged with the seam's vertex by the cut itself.
- S9605 (a chamfer over a boss on the hollowed plate; the corpus accepts a
  refusal): traced in mitcad#3576 (below).

### S9605: the chamfer under a boss (mitcad#3576)

The plate hollowed closed (walls 0.24), a boss (a cylinder of 0.24, 0.48
high) on its top centred at (499.759999, 0), its foot 0.000001 inside the
closing point, then the top's outline (one closed edge from the closing
point) chamfered 0.4 across the top and 0.2 down. Rebuilt in DRAW on the
dev chain with 3576 (`mitcadchamf`, the walk traced with
`MITCAD_TRACE_FILLET_WALK`): the same chamfer of the plate without the boss
builds; with the boss it fails with Failure_Stripe, contour 1 (MitCad says
"the geometry kernel's computation of the bevel along an edge fails").

1. The walk is right as far as it goes: from the spine's point 7.6 along
   the edge it runs all round the plate, 139 points from 0.31 to 2104.19
   along the guide, and ends at both sides on the top's arc it meets, the
   boss's foot circle, at (499.581, 0.160) and (499.616, -0.192): the
   chamfer's contact on the top, 0.4 in from the outline, runs into the
   boss's foot, which reaches 0.48 in, for 0.35 mm across the closing
   point.
2. The first wrong point: the stripe is then walked on past the spine's
   end over that gap (the run-on of port patch 2970, as over a notch), but
   the edge is closed and its spine is not periodic (the trace's
   "periodic 0"; its curve is the clamped B-spline, closed but not
   periodic), so the guide past the end is the spine's straight extension
   (port patch 2993): the run-on starts at (998.36, 0.04, 1),
   498 mm off the plate, and the chamfer's section function finds a
   degenerate section there (`BlendFunc_Corde::TangentOnS`,
   Standard_DomainError), which fails the stripe.
3. There is no chamfer to build across the gap even with the run-on taken
   round the loop: the boss stands on the material the chamfer would take
   away, and its wall would have to be carried down onto the chamfer's
   face. The join over a narrow face (2970, `JoinOverNarrowFaces`) cuts the
   face between the two ends (a notch's wall, which keeps what lies
   beyond the cut); it never extends one, and a dressup that extends
   another feature's face is not what ChFi3d does. A refusal is the right
   answer, as the corpus allows; what would make it say why is a test
   before the walk that the contour's contact runs into a face standing
   on the contact's face (a boss's foot) across the spine, not a narrow
   face the blend can cut.

### The top loop at the closing point, traced further (mitcad#3576, second round)

The stress run after port patch 3576 (mitcad-cli built from the branch
before mitcad#3616 merged) still refused S0535, S5996 (the top loop rounded
0.28, the notch 2e-5 and 1e-4 clear of the closing point), S7772, S7922
(chamfered 0.4 across, 0.2 down, the same two places) and S8631 (the
hollow's top loop rounded 0.1, the 1e-4 place). Rebuilt in the OCCT lab on
the port chain of dev 40103d819d (the plate of lab case
`3433-rim-sliver-between-seam-and-notch`, `mitcadblend`/`mitcadchamf` of
every top edge, `MITCAD_TRACE_FILLET_WALK`): all four roundings and
chamfers fail there too, so the refusals stand on current dev; with the
notch 1.5 from the closing point both are the plate's dressup less the
notch exactly.

The stripe is the long top edge and the sliver (closing point to the
notch) as one spine, 0 to 2104.07005. Its first piece walks from the
notch's far side round the plate to the side's seam (w 2104.07001, the
side's contact on the seam, at (500, 0, 0.72) for the rounding); the end
piece starts there and has 4e-5 of spine (2e-4 at the 1e-4 place) before
the notch wall's vertical edge on the side.

1. **First wrong point: `ChFi3d_Builder::ComputeData` of the end piece.**
   Its first walk is right: the first step leaves the side's face, is
   halved down to under twice the guide's tolerance (3.75e-5), and port
   patch 1802's rule ends the walk on the notch wall's edge, two sections
   (w 2104.07001 to 2104.07005, the side's contact from the seam to
   (499.999998, 0.000020)). `ComputeData` wants four sections (`nbptmin`)
   and walks the piece again with steps of a fifth of it (8e-6) and the
   guide's tolerance shrunk alike (1.6e-6). At that scale the first step's
   contact on the side classifies ON (the seam and the notch's edge are
   2e-5 apart, both within the classification's tolerance of the start),
   and 1802's rule takes only a step that is OUT on one face: the step is
   halved to nothing and the walk drags ("the walk drags", 1 point; the
   stripe's path fails, MitCad's "the rounding along an edge stops part of
   the way"). The trace of the walk's first steps shows this at both
   places, for the rounding and the chamfer.
2. Tried in the lab, not kept: a piece whose walk runs from one
   restriction to another with both contacts within four times the 3d
   tolerance (`tolapp3d`) kept as first walked. Every item's stripe is then
   computed, and the end at the notch's near vertex fails next: its corner
   needs the end piece carried across the seam into the piece before it,
   port patch 3304's `WalkedAcrossSeamAtEnd`, which refuses for two
   reasons: it measures the end piece with its run-on past the notch (the
   top's contact runs on over the guide's extension to w 2775, kept for the
   join over the notch), and the side's surface is not periodic. With both
   lifted (the stretch counted up to where the side's contact meets the
   notch's edge; the merged walk on a periodic copy of the side, the
   extrusion of the clamped closed curve made periodic, the same geometry
   and parameters) the merge runs, but the bodies are wrong: the chamfer at
   the 1e-4 place is one solid valid by checkshape but self-interfering
   (bopcheck), 0.0217 mm3 short of the plate's chamfer less the notch (the
   notch's own edge bevelled: the corners' reading, not the join's); the
   rounding there is an invalid solid; at the 2e-5 place the rounding's
   merge finds no guide holding the run-on's end (2775; the guide ends at
   2747), and without the merge the rounding is an invalid solid 17.27 mm3
   off in a box at the notch.
3. Port patch 2970's join of the stripe's two ends over the notch
   (`JoinOverNarrowFaceFrom`) fails at both places, as with the notch 1.5
   away, where the result comes from the corners at the notch's vertices.
   At the closing point its guide (the ball centres of the end piece) has
   too few centres past the other end's (the end piece is 4e-5 long);
   sampled on into the piece before it (four widths), the guide is built
   and the join's walk on the side's unbounded surface fails (that surface
   stops at the seam).
4. The same plate with its outline made periodic in DRAW (the clamped
   curve's `setperiodic`, its closing knot removed or kept) does not help:
   the end piece drags the same way, and with the notch away the dressups
   come out invalid. MitCad's closed fitted spline stays clamped
   (core/solver/src/spline.rs, `interpolate_with`).

What is needed, not tried yet: at the side's seam the seam and the notch
wall's edge are one restriction within the tolerance (2e-5 and 1e-4 apart
against the 3d tolerance of 1e-4). The first piece's end section, its
contact on the seam, should end the stripe on the notch's edge (its arc
taken as that edge, as the piece with the notch away ends), with no piece
of its own between them; the end's corner and the join over the notch
then see the same end as with the notch 1.5 away, the seam inside the
first piece's last section. S8631's loop (the hollow's top, the 0.0001
edge from the closing point to the notch) has the same end; its refusal
names the same failed walk (not rebuilt in this round).

## Tests

- geometry.port.3172 (geometry/tests/port/p3172-notched-plate-rim-and-cap.cpp,
  OCCT alone): the rounding and the chamfer of the plate's top loop, the
  boxes hollowed.
- cli.notched_plate_top_loop_dressups (tools/cli/tests): MitCad's Fillet
  and Chamfer of the plate's top face's loop with the notch at (0, -110).
- geometry.port.3443
  (geometry/tests/port/p3443-notched-spline-plate-hollowed-beside-its-seam.cpp,
  OCCT alone): the plate with the notch 0.0001 from the closing point
  hollowed 0.2 inward, the top removed, against the walls built by hand.
- cli.notched_plate_hollowed_beside_seam (tools/cli/ctests): MitCad's Shell
  of the plate with that notch, the top removed, 0.2 inside: one body, and
  in a box at the outline's far end the same walls as the plate shelled
  without the notch.
- geometry.port.3576
  (geometry/tests/port/p3576-closed-offset-of-notched-plate-beside-its-seam.cpp,
  OCCT alone): the plate with the notch at S0705's and S8631's places,
  undrafted and drafted 3 degrees either way, offset by -0.24 with sharp
  joins: one valid solid each, against the cavity built by hand, and the
  body less it one valid solid.
- cli.notched_plate_closed_hollow_beside_seam (tools/cli/ctests): MitCad's
  closed Shell (0.24 inside, no face removed) of the plate with the notch
  at S0705's place, drafted 3 degrees, and at S8631's, undrafted: one body
  each, and in a box at the outline's far end the same walls as the plate
  without the notch, drafted alike, shelled the same way.
