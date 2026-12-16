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
- **3739** (mitcad#3739) fixes the top loop's rounding and chamfer with the
  notch at the closing point (S0535, S5996, S7772, S7922): the seam and the
  notch wall's edge, within the tolerance of each other, are one boundary;
  the walked piece is carried over the sliver to the wall's edge, and the
  join over the notch walks across the seam on a periodic copy of the side
  ([below](#3739-the-seam-and-the-notchs-edge-as-one-boundary)). S8631 (the
  hollow's top loop) is traced, not solved: its rounding fails with the
  notch away from the seam too, and the carried end's corner needs more
  below a rounding of 0.1
  ([below](#s8631-and-the-carried-ends-corner-traced-mitcad4037)).
- **4292** (mitcad#4292) makes the top loop's chamfer with the notch away
  from the seam fast: the chamfer's join over the notch took the far end's
  whole piece into its guide and the walk dragged, 90 s in DRAW; its guide
  now stops forty sizes past the notch, as 3739's did across a seam
  ([below](#4292-the-chamfers-join-guide-stopped-past-the-notch)).
- **4923** (mitcad#4923) builds the top's outline alone chamfered with the
  notch's top edge 1.76e-5 from the seam (S7922): the join's try that
  walks the whole far piece again had a guide of 49 samples of 2100 mm of
  spine, which strayed 0.2 mm into the top beside the closing point, and
  its walk threw at a section tangent to the side; that guide is now
  sampled as densely as the far piece's forty sizes
  ([below](#4923-the-chamfers-join-guide-dense-along-a-whole-piece)).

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
names the same failed walk (not rebuilt in this round). Done by port patch
3739 for the rounding and the chamfer
([below](#3739-the-seam-and-the-notchs-edge-as-one-boundary)).

## 3739: the seam and the notch's edge as one boundary

### 3739-chfi3d-seam-and-notch-edge-as-one-boundary-at-a-pieces-end

Built in the OCCT lab on the dev chain (the plate of lab case
`3433-rim-sliver-between-seam-and-notch`, `mitcadblend`/`mitcadchamf` of
every top edge, the walk traced with `MITCAD_TRACE_FILLET_WALK`; lab case
`3739-seam-and-notch-edge-one-boundary`), with the notch 2e-5 and 1e-4
from the closing point (its centre 0.24002 and 0.2401 from it):

1. **The walk's end.** The first piece's walk ends on the side's seam at
   (500, 0, 0.72) for the rounding (0.8 for the chamfer), 3.9e-5 (2.0e-4)
   along the spine short of its end; the notch wall's vertical edge at the
   spine's end vertex lies 2e-5 (1e-4) from that point, within the 3d
   tolerance (1e-4; the spine's tolerance is 3.75e-5). Now that piece is
   carried on to the wall's edge without a walk of its own: its surface
   and its contacts are B-splines whose end spans' polynomials are carried
   on past their ends, their parameters kept (a Bezier subdivision outside
   the span), up to where the contact on the side, moved by the side's
   period past the seam, meets the edge (the point found on the edge to
   1e-11 or better). Its end there takes the transition a walk's end on
   that edge has (the edge's orientation in the face), and the piece is
   split back eight widths into an end piece on the same surface carrying
   the crossing of the seam, as port patch 3304 splits a walk across a
   periodic seam; its points on the seam take the seam's distance from the
   edge as their tolerance. The walk at the seam's split, with the notch
   away, has on both sides of the seam the same transition, each on its own
   use of the seam: so do these points. Splitting back four widths, as 3304
   does, left the join below no start inside the end piece.
2. **The join over the notch** (port patch 2970). With the end carried it
   was refused by 3573's rule for ends carried across a seam (the notch's
   own blend must lie under the joined one, `contactUnder`): such an end is
   the end with the notch away, where the join drops the notch's blend
   (the right result, the plate's dressup less the notch), so the rule
   skips it. The join's walk starts four radii before the end, before the
   seam, and the side's surface stops at its seam (closed, not periodic):
   it now walks on a periodic copy of the side. A clamped closed B-spline
   is a periodic one with its closing knot at the multiplicity of its
   degree (each span's basis takes the degree's number of knots on each
   side, the same on both), checked at 201 samples to 1e-7. Started in the
   side's own period, the walk runs on across the seam; started a period
   off (u = -0.001), it dragged at its first step. Its stretch off the side
   (over the notch) was found by 2000 samples over the 1050 mm the walk
   runs on round the loop, half a millimetre apart, wider than the notch
   (0.48): found or not by where the walk started. It is now sampled in
   steps of a twentieth of the blend's size from the start past both ends.
   The joined piece from the start to the notch's wall crosses the seam
   2e-5 (1e-4) before its end on the wall's edge: it carries that crossing
   at its end, the seam cut at its end point, which takes the seam within
   its tolerance (one vertex for the seam and the wall's edge); a piece of
   its own between them, shorter than the tolerance, gave closed edges of
   9e-6 at single vertices, and a junction of two surfaces at the crossing
   lay along the wall's cut (the wall there is nearly the section's plane),
   a self-intersecting wire. The pieces past the notch have their contact
   moved into the side's period. A chamfer's guide (the spine, the notch
   line, the other end's spine) took the other end's piece round the whole
   loop, 49 samples 43 mm apart, and its walk dragged 5.7 past the notch:
   it is taken forty sizes along at most.
3. **Results** (in boxes 6, 2 and 1 across about the notch, from z = 0.55
   up, above the notch's floor):

   | Item | Before | After |
   |---|---|---|
   | rounding 0.28, notch 2e-5 (S0535) | the walk drags, path failed | one valid solid; 7.702894, 0.823296, 0.173783 mm3, the plate's rounding less the notch (at 1e-4) the same |
   | rounding 0.28, notch 1e-4 (S5996) | the walk drags, path failed | one valid solid (its box commons fail, below) |
   | chamfer 0.4 x 0.2, notch 2e-5 (S7922) | the walk drags | one valid solid; 7.568013, 0.782528, 0.156373 mm3, the plate's chamfer less the notch (at 1e-4) the same to 1e-6 |
   | chamfer 0.4 x 0.2, notch 1e-4 (S7772) | the walk drags | one valid solid (its box commons fail) |

   The booleans of these bodies with a box fail at random where the
   notch's floor meets the seam, and lower down at any height for some:
   the notched plate itself has the notch floor's vertex 1e-4 (2e-5) from
   the seam with a tolerance of 0.0019 (`bopcheck`: V/E), which every
   dressup keeps. The plate's dressup less the notch at the 2e-5 place
   gave nothing for the rounding and a chamfer 0.0127 mm3 large in the
   6 mm box, an 8e-5 shift of the notch moving it by some 1e-6.
4. **S8631** (the plate hollowed 0.2 inward, the top removed, the notch at
   1e-4, the hollow's top outer loop rounded 0.1): the walk is carried to
   the wall's edge as above, but the join over the notch does not apply
   (the notch cuts through the wall, the wall's top is not one face over
   it), and the corner at the notch's vertex then gives an invalid solid
   (the outer side and the notch's wall not closed). MitCad refuses it as
   before (geometry/src/dressup.cpp checks the result; its message now
   names the invalid result, not the failed walk). Not traced further; the
   first suspect is the corner at the end vertex with the notch edge's own
   stripe, which reads the end piece's contact on the side in the side's
   period past the seam (u < 0 before the crossing) on the side's own
   surface, closed but not periodic, where the join above needed the
   periodic copy. (With the notch 1.5 away, the same hollow, built the
   same way in DRAW, was not done: no reference there.)
5. **Beside port patch 3816** (taken in on dev's chain after this patch was
   first made): patch 3816 carries the crossing of a seam into the join's
   pieces too (ChFi3d_CarrySeamCrossing), for faces periodic across their
   seam only; on the plate's side, closed but not periodic, it gives up,
   and with it the join. Where an end was carried onto the end edge here,
   this patch's own carry (step 2) does it and patch 3816's is left out.
   Patch 3816's rule that only analytic carried ends of a rounding keep
   patch 3573's check needs nothing more: a carried end of this patch is a
   B-spline piece; for a chamfer the carried ends of this patch are left
   out of that check as before.

Of the lab's shared set: see opencascade-patch-tests.md, section 3739.

## S8631 and the carried end's corner, traced (mitcad#4037)

Traced in the OCCT lab on dev's chain with patch 3739 (lab case
`4037-notched-plate-rim-rounded-at-the-closing-point`; the walk and the
corners traced with `MITCAD_TRACE_FILLET_WALK` and temporary traces, not
kept). The hollow was built two ways: by the offset as in lab case
`3739-seam-and-notch-edge-one-boundary` (`offsetparameter 1e-7 p i`, the
notch 1e-4 from the closing point; with the notch 1.5, 3, 20 or 200 from
it that offset fails, so it gives no reference), and by hand as in lab
case `3443-notched-spline-plate-hollowed-beside-its-seam` (the notched
plate less the outline offset 0.2 inward from z = 0.2 up, less a cylinder
of 0.44 about the notch's axis from z = 0.3 up), which builds with the
notch anywhere. The hollow's rim is 0.2 wide; at the notch it wraps round
it (the notch's top arc of 0.24 outside, the cavity's arc of 0.44 inside).

1. **S8631's own rounding is not a seam case.** The item rounds the rim's
   outer chain (the long outline edge and the 1e-4 sliver from the seam to
   the notch) and its inner edge, 0.1 each: the two roundings take the
   whole 0.2 of the rim (a full round). The rounding fails the same way
   (the outer chain's contour, "the rounding stops part of the way") with
   the notch 1e-4, 3 and 20 mm from the closing point, by the offset and by
   hand. Each chain alone builds at the closing point (the outer chain one
   valid solid since patch 3739), and the hollow without a notch rounded
   0.1 on both loops is one valid solid. First wrong point: the inner
   stripe's ends at the cavity's arc are run on past the spine along its
   guide until its contact on the rim's top meets the notch's top arc (at
   0.09: both ends at (499.8394, 0.4372, 1)), across the outer stripe's
   contact; the outer stripe is then walked again in short pieces near
   both ends of the notch (w 0.33 to 0.67 and 1.0 to 2.07 at the far end,
   2103.05 to 2103.73 at the near end) and those walks drag at their first
   step. At 0.09 (a strip of the top left between the two) the same pair
   builds with the notch 3 or 20 mm away; at 0.1, where the two contacts
   are one line along the rim but part round the notch, it fails
   everywhere, and at 0.12 (the roundings overlapping) both contours fail.
   What is needed: a top face consumed by two roundings along its length
   whose contacts part at its ends (round a notch), the face surviving
   only there. That is not done by any port patch; mitcad#4043 carries it.
2. **The carried end's corner when the blend is narrower than the notch's
   reach (patch 3739).** On the plate itself (no hollow), the top outline
   chain rounded 0.05, 0.08 and 0.09 fails at the notch's near vertex at
   the closing point (a failed corner, no message), while 0.1 to 0.28 build;
   with the notch 3 mm away every radius builds. Patch 3739 carries the
   walk over the seam to the notch wall's edge; the contact on the top is
   then left inside the top, 0.0175 (0.09) to 0.0218 (0.1) short of the
   notch's top arc, which the line of the contact meets only past the
   wall's edge (with the notch away the walk runs that contact on to the
   arc: the piece ends at w 2104.1018, past the spine's end 2104.07005).
   With one contact off its edge, ChFi3d_Builder::PerformIntersectionAtEnd
   hands the corner to PerformMoreThreeCorner, whose plate filling
   (GeomPlate's Perform) throws Standard_NoSuchObject below 0.1 and
   happens to build from 0.1 up. Tried in the lab, not kept: the carry
   running the top's contact on over its own polynomial to the notch's top
   arc (Geom2dAPI_InterCurveCurve of the carried contact and the arc's
   curve on the top; at 0.09 it meets it at (499.908765, 0.007895, 1), the
   point the regular walk reaches): the corner is then the one-face corner
   on the notch's wall, as with the notch away, but the solid is invalid at
   0.09 and at 0.1 (the side face's and the notch wall's wires not closed,
   bopcheck V/V and V/E): the corner's cut across the side, whose end
   piece carries the seam's crossing (its contact past the seam in the
   side's other period on a surface closed but not periodic), does not join
   the side's boundary. That is the corner the hollowed rim's outer loop
   meets too (the S8631 entry of the section above). What is needed: the
   one-face corner at an end carried across a seam, on a periodic copy of
   the face as the join over the notch does. mitcad#4044 carries it.

The five items' stress rerun with dev's mitcad-cli and
`tools/occt-port-proof.py 3739` need a MitCad build; they are left to the
orchestrator's runs (the lab's results for S0535, S5996, S7772 and S7922,
one valid solid each, are those of section 3739 above). mitcad#4077 holds
them: the rerun is the stress corpus' run of the five items (S0535, S5996,
S7772, S7922, S8631, two jobs) with a mitcad-cli built from dev, the proof
`python3 -I tools/occt-port-proof.py 3739` (its ctest geometry.port.3739,
two test functions, both registered by the port tests' glob). Expected:
the four plate items build; S8631 builds or fails only on mitcad#4043 (the
rim's full round of 0.1 ending round the notch) or mitcad#4044 (the
carried end's corner below 0.1); an item failing otherwise gets a ticket
of its own.

Since mitcad#4043, mitcad#4044, mitcad#4066 and mitcad#4171 are on dev,
the rerun of the five items is part of the check itself (mitcad#4077): each
item is a cli test of its own (the Tests list below), its commands those of
the stress corpus' item, so a check that runs the cli tests runs them
with the mitcad-cli it builds. Their first run, in bundle-dev-903's check:
S0535, S5996 and S7772 one body each with the volume of the plate's
dressup less the notch, S8631 one body. S7922 (the outline alone chamfered
0.4 across, 0.2 down, the notch 2e-5 from the seam) is still refused: the
chamfer's section function has no tangent on a face
(BlendFunc_Corde::TangentOnS). The same chamfer at 1e-4 builds, and so does
the rounding at 2e-5; geometry.port.3739's whole top loop chamfered at
2e-5 is valid in OCCT alone, but the outline alone chamfered there is in
no port test. Neither mitcad#4043 nor mitcad#4044 covers it (4044's
carried end corner is for roundings), so it is mitcad#4923's, and its
cli test is a known failure until then. The proof
`python3 -I tools/occt-port-proof.py 3739` is still the orchestrator's
run. (Built since port patch 4923, its test now expects the body:
[below](#4923-the-chamfers-join-guide-dense-along-a-whole-piece).)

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
- geometry.port.3739
  (geometry/tests/port/p3739-notched-plate-top-loop-at-the-closing-point.cpp,
  OCCT alone): the plate's top loop rounded 0.28 and chamfered 0.4 across,
  0.2 down with the notch 2e-5 and 1e-4 from the closing point: one valid
  solid each, and in boxes about the notch above its floor the plate's
  dressup less the notch (at the 1e-4 place) to 1e-5.
- cli.notched_plate_closing_point_rounded_2e5, _rounded_1e4,
  _chamfered_1e4, _chamfered_2e5 and _hollow_rim_rounded
  (tools/cli/ctests/notched-plate-closing-point-stress-items.cmake,
  mitcad#4077): the five stress items S0535, S5996, S7772, S7922 and S8631
  with MitCad's own commands, one test each. S0535, S5996, S7772 and S7922
  (since port patch 4923, mitcad#4923): one body each, the same volume as
  the plate's dressup (its whole top loop) less the notch at the 1e-4 place
  (relative 1e-7 for the roundings, 6e-8 for the chamfers, as
  cli.notched_plate_top_loop_dressups). S8631: one body.
- geometry.port.4923
  (geometry/tests/port/p4923-notched-plate-outline-chamfered-at-the-closing-point.cpp,
  OCCT alone): the top's outline alone chamfered 0.4 across, 0.2 down with
  the notch at the cli tests' places of S7922 and S7772: one valid solid
  each, and in boxes about the notch above its floor the plate's chamfer
  less the notch (at the 1e-4 place) to 1e-5.

## 4044: the carried end's corner on the notch's wall

### 4044-chfi3d-carried-end-corner-across-a-closed-sides-seam

Follow-up of mitcad#4037 (traced there: on the plate itself, no hollow,
the top's outline chain alone rounded 0.05, 0.08 and 0.09 failed at the
notch's near vertex with the notch 1e-4 from the closing point; 0.1 to 0.28
built, and every radius built with the notch 3 mm away). Built in the OCCT
lab on dev's chain (patch 3739 the last), lab case
`4044-carried-end-corner-on-the-notch-wall`.

1. **The other contact.** Patch 3739 carries the walk ending on the side's
   seam over the sliver to the notch wall's vertical edge on the side; the
   contact on the top is carried to the same section, where it lies inside
   the top, 0.0175 (0.09) to 0.0218 (0.1) short of the notch's top edge.
   With the notch away the walk ends with that contact on the top edge
   (its line meets it past the wall's edge: the piece ends at w 2104.1018,
   the spine at 2104.07005). With one contact inside its face the corner
   at the vertex (three edges, one stripe: PerformOneCorner) found no face
   holding both ends and handed the corner to PerformIntersectionAtEnd,
   which filled it as one of more edges (PerformMoreThreeCorner); its plate
   threw Standard_NoSuchObject below 0.1. Now the carry runs that contact
   on over its own polynomial, at most one blend width, to an edge of the
   top at the vertex (at 0.09 it meets the notch's top edge at (499.908765,
   0.007895, 1), the point the walk reaches with the notch away), its end
   on that edge as a walk's; the corner is the one-face corner on the
   notch's wall.
2. **The wall edge's transition.** That corner then gave an invalid solid
   (the side's and the wall's wires not closed, as mitcad#4037 found): the
   side face kept the wall edge's part above the rounding, the 1e-4 top
   edge from the closing point and the outline's top edge, and dropped the
   wall edge's part below. Patch 3739 gave the carried end on the wall's
   edge the edge's orientation in the side face as the solid holds it
   (the side REVERSED there), reversed at a start; a walk's end on an edge
   (ChFi3d_FilCommonPoint) takes the edge as in the face taken FORWARD and
   composes its orientation with the contact's transition on the face. So
   it does now, for both contacts. The one-face corner across the seam
   needed no periodic copy of the side (which the ticket had expected):
   the corner cuts the blend by the notch's wall, and the side only takes
   the contact's curve, whose crossing of the seam patch 3739 already
   carries.
3. **The points on the seam.** The solid was then valid, but bopcheck
   found a vertex/vertex interference the notched plate does not have: the
   seam's cut (the walk's point on it) and the end on the wall's edge, 1e-4
   apart, joined by a 1e-4 piece of the contact, and patch 3739 gives the
   points on the seam the seam's distance from the wall's edge (1e-4) as
   their tolerance. With the crossing carried at the piece's end instead
   (one vertex for both, as where patch 3739's join ends there) bopcheck
   was clean, but the strip of the side between the seam and the wall's
   edge was pinched to a vertex whose tolerance covers its width, and
   every box common cutting across that strip below the vertex came out
   empty (the boolean: "edges too small to split", faces left
   unclassified); boxes from above the vertex were exact. Now, where the
   other contact is run on, the seam's points take their own distance from
   the seam, the contact and the blend as their tolerance (about 1e-5):
   the strip is closed by the 1e-4 contact edge as the top's 1e-4 edge
   closed it in the notched plate, and nothing interferes that does not in
   the plate.
4. **Results** (the top's outline chain, the notch 1e-4 from the closing
   point; volumes in boxes from z = 0.55 up, above the notch's floor, of
   6 mm about the notch, 2 mm beside the notch short of the closing point
   and 1.9 mm over the rim past it, against the plate's rounding less the
   notch):

   | Radius | Before | After |
   |---|---|---|
   | 0.05, 0.08, 0.09 | failed at the notch's vertex | one valid solid, the three boxes the plate's rounding less the notch to 1e-6 mm3 (0.09: 7.787843, 1.728712, 0.921972) |
   | 0.1, 0.12, 0.15, 0.2 | a valid solid, self-interfering (bopcheck V/V), the filled corner up to 1.1e-4 mm3 off in the 6 mm box (0.1: 7.785668 against 7.785560) and 3.4e-5 in the 2 mm one | one valid solid, the boxes to 1e-6 (0.1: 7.785559, 1.728334, 0.921196) |
   | 0.28 | one valid solid | the same (its contact on the top passes the notch: no run-on) |

   bopcheck finds in each result after the patch only the notched plate's
   own V/E (the notch floor's vertex 1e-4 from the seam).

   The 6 mm box's common of the 0.28 rounding comes out empty with and
   without this patch: there patch 3739's corner leaves the seam and the
   wall's edge one vertex (tolerance 1.8e-4) and the strip between them
   pinched, as in item 3; the two boxes off the closing point are exact
   (mitcad#4066 carries that strip: made since port patch 4066,
   [below](#4066-the-join-over-the-notch-past-the-seam)).
   The 2 and 1 mm boxes about the notch fail on the notched plate itself.
   With the notch 3 mm away nothing changes (no carry).
5. **The hollows.** The wall edge's transition (item 2) was wrong at
   every end patch 3739 carries on a side the solid holds REVERSED. Two
   hollow items of the lab's set change with it: the offset hollow's top
   outer loop rounded 0.1 (lab case 3739-seam-and-notch-edge-one-boundary,
   row hfil, the S8631 entry of section 3739, item 4) is now one valid
   solid instead of an invalid one, and the hand-built hollow's rim, outer
   chain and inner edges rounded 0.09 (lab case
   4037-notched-plate-rim-rounded-at-the-closing-point) one valid solid
   instead of failing; bopcheck finds in both only the unrounded hollow's
   own V/E. Neither has a reference with the notch away (the offset fails
   there): valid, not compared. The hand-built hollow at 0.1, a full round
   of the rim, still fails with the notch anywhere (mitcad#4043).

Tests: geometry.port.4044
(geometry/tests/port/p4044-notched-plate-outline-rounded-at-the-closing-point.cpp,
OCCT alone): the outline rounded 0.05 to 0.28 with the notch 1e-4 from the
closing point, one valid solid each with no more self-interferences than
the notched plate, and in the boxes above the notch's floor the plate's
rounding less the notch to 1e-5. Of the lab's shared set: see
opencascade-patch-tests.md, section 4044.

## 4066: the join over the notch past the seam

### 4066-chfi3d-carried-end-seam-cut-apart-from-the-end-edge

Follow-up of mitcad#4044 (its item 4: the 0.28 rounding's 6 mm box).
Built in the OCCT lab on dev's chain (patch 4044 the last), lab case
`4066-seam-cut-apart-from-the-notch-wall-edge`, with the notch 1e-4 from
the closing point: the top's outline alone rounded 0.28, and the whole top
loop rounded 0.28 and chamfered 0.4 across, 0.2 down.

1. **Where the vertex came from.** All three are joined over the notch
   (port patch 2970, across the side's seam on its periodic copy since
   3739), not cornered at the carried end: patch 3739's carried end piece
   is replaced by the join's pieces, and the piece before the notch's wall
   crosses the seam 1e-4 (in w and in space) before its end on the wall's
   edge. Patch 3739 carried that crossing at the piece's end (the seam cut
   at the end's point, its tolerance raised to take the seam), so
   `ChFi3d_SplitContactAtSeam` cut the seam at the end's own data-structure
   point: the seam and the wall's edge ended at one vertex, and the strip
   of the side between them (1e-4 wide, from the notch's floor up to the
   dressup) was pinched there. The vertex's final 1.8e-4 came from the
   data structure's completion (`ChFi3d_Builder::Compute`), which raises
   every point to the tolerance of each curve through it: the cut of the
   join's piece by the notch's wall (`cutBetween`, the intersection's
   `TolReached3d`, 1.8e-4); the walk's line on the side declares 9.8e-5.
2. **The seam cut at the walk's own point.** The crossing is now carried
   where the piece's contact on the side reaches its period's bound
   (bisection on its p-curve on the periodic copy; w 2102.9482, the piece
   ending at 2102.9483), the seam's point taking its own distance from the
   seam, the contact and the blend (1.9e-7) as tolerance; the end on the
   wall's edge, in that piece and in the cut piece past it, its own
   distance from the edge and from both pieces' contacts and blends
   (1.1e-6; the edge's own 5e-6). `ChFi3d_SplitContactAtSeam` then splits
   the contact at the crossing, and its part from the seam to the wall's
   edge, 1e-4 long, closes the strip as the top's 1e-4 edge closed it in
   the notched plate (as patch 4044's run-on ends do).
3. **The contacts' tolerances.** With the points so, both still came out
   raised by the curves through them (the seam's to 9.8e-5, the end's to
   1.8e-4): two vertices 1e-4 apart, bopcheck V/V. Measured at 401 samples
   against their faces and blends, the walk's line on the side keeps to
   1.2e-6 and the wall's cut to 1.24e-5: those two curves take twice their
   measured deviation where it is below their estimate (2.4e-6, 2.5e-5).
   The result's two vertices end at 9.3e-6 (the short edge's tolerance
   once the faces are made same-parameter) and 2.5e-5.
4. **Only where the edge can be split.** With the notch 2e-5 from the
   closing point (3739's first place) the same cut gave a 2e-5 edge whose
   vertices ended at 9.3e-6 each: valid, but the boolean found it too small
   to split and the box commons, which patch 3739's single vertex gives
   there, came out empty. The seam is now cut apart only where that edge
   reaches past both points' tolerances by at least half the walk's 3d
   tolerance (5e-5); at 2e-5 the crossing stays at the end as before.
5. **Results** (boxes about the notch at 1e-4, from z = 0.55 up unless
   said, against the plate's dressup less the notch):

   | Item | Before | After |
   |---|---|---|
   | outline rounded 0.28 | valid, one vertex (1.8e-4); box 6 from 0.55 and 0.6 empty, from 0.75 4.237396 | valid, bopcheck only the plate's V/E, two vertices (2.5e-5, 9.3e-6); box 6 7.702894, from 0.6 6.836497, from 0.75 4.237396, all the reference |
   | top loop rounded 0.28 | valid, box 6 empty | the same as the outline: 7.702894, 6.836497, 4.237396 |
   | top loop chamfered 0.4 x 0.2 | valid, box 6 empty | valid, two vertices (9.7e-6 each); 7.568013, 6.701616, 4.102425 (reference 7.568014, 6.701617, 4.102426) |
   | the same three at 2e-5 | valid, boxes made | unchanged |

   The 2 and 1 mm boxes about the notch at 1e-4 stay empty: the notched
   plate's own commons with them are empty too (its 6 mm box is made,
   7.797573). That is the notched plate's own boolean (the notch floor's
   vertex 1e-4 from the seam, tolerance 0.0019), before any dressup.

Tests: geometry.port.4066
(geometry/tests/port/p4066-notched-plate-join-seam-cut-apart-from-the-wall.cpp,
OCCT alone): the three dressups with the notch 1e-4 from the closing
point, one valid solid each with no more self-interferences than the
notched plate, two vertices on the contact's height whose tolerances keep
apart, and the 6 mm box from z = 0.55, 0.6 and 0.75 made and the plate's
dressup less the notch to 1e-5. Of the lab's shared set: see
opencascade-patch-tests.md, section 4066.

## 4292: the chamfer's join guide stopped past the notch

### 4292-chfi3d-chamfer-join-guide-forty-sizes-along-the-far-piece

mitcad#4292 (follow-up of mitcad#4269): geometry.port.3172 took 170 to
250 s of its 300 s limit in the bundle checks, 168 s of it in one step,
the top loop of the plate with the notch at (0, -110) chamfered 0.4
across and 0.2 down. Built in the OCCT lab on dev's chain (lab case
`3739-notched-plate-times`, and the chamfer alone as the test builds it,
`StopChainsAtTurns` and tangent edges): the notched plate's chamfer took
91.5 s in DRAW, the plate's without the notch 8 ms, the notched loop's
rounding 0.28 about 0.1 s.

1. **Where the time went.** The chamfer is joined over the notch (port
   patch 2970's join, taken for chamfers by 3426). A chamfer's join walks
   along a guide made of A's spine from the walk's start to A's vertex, the
   line where the side and the top meet over the notch, and B's spine from
   B's vertex along B's end piece: 49 samples of that last part whatever
   its length. Patch 3739 limited it to forty sizes past B's vertex, but
   only for an end carried across the side's seam (the notch at the
   closing point); with the notch away from the seam B's piece was taken
   whole, its samples far apart, the guide strayed from the chamfer's
   sections and the walk dragged, as 3739 found across the seam.
2. **The guide stopped forty sizes past the notch for every chamfer's
   join.** The joined piece is cut half a size past the notch's far side
   (where its contact is back on the side, or past the cut by the notch's
   wall) and B's piece trimmed there, so the walk never needs B's piece
   farther than a few sizes. The rounding's join samples the ball centres
   of the pieces' own sections and is unchanged.
3. **Results.** The notched plate's chamfer takes 33 to 76 ms in DRAW
   (91.5 s before): one valid solid, and in the box 10 across at the seam
   the plate's chamfer, both differences 0, as before.
   cli.notched_plate_top_loop_dressups and its script round trip chamfer
   the same plate through MitCad's Chamfer and should drop by as much.

Test: geometry.port.3172's chamfer step (the notched plate's chamfer must
take under 10 s times the time scale; 168 s in bundle-dev-762's check
before). Of the lab's shared set and OCCT's groups: see
opencascade-patch-tests.md, section 4292.

## 4923: the chamfer's join guide dense along a whole piece

### 4923-chfi3d-chamfer-join-guide-dense-along-a-whole-piece

mitcad#4923 (follow-up of mitcad#4077): the stress corpus' item S7922, the
top's outline alone (not the notch's edge) chamfered 0.4 across the top,
0.2 down the side, the notch's top edge a sliver along the rim from the
closing point, was refused by MitCad ("cannot meet the face beyond it",
the kernel's BlendFunc_Corde::TangentOnS). Traced in the OCCT lab on dev's
chain (patch 4702 the last), lab case
`4923-outline-chamfered-at-the-closing-point`, the walk traced with
`MITCAD_TRACE_FILLET_WALK` and a temporary backtrace at the throw (not
kept).

1. **The place.** The lab cases of 3739 put the notch 0.24002 along the
   outline from the closing point (straight); MitCad's cli test of S7922
   has its centre at (499.97444631, 0.23865345), where the notch's top
   edge is 1.76e-5 along the rim from the seam. At 0.24002 the outline
   alone builds; at the cli test's centre it throws, with the long outline
   edge, the sliver or both given, with tangent edges or not. With the
   notch at S7772's centre (9.8e-5) it builds.
2. **The first point that deviates from the run at 9.8e-5.** Both runs
   walk the outline (0 to 2104.070, 140 points), carry the end over the
   seam to the notch wall's edge (patch 3739; the end piece from w
   2100.492) and then join the two ends over the notch (port patch 2970,
   for chamfers 3426). `JoinOverNarrowFace` tries a start four and twelve
   widths before the end, then the whole end piece, first from the
   outline's far end (A at w 0, its piece the walked one, 0 to 2100.49).
   The four and twelve widths fail alike in both runs (no path past the
   notch). The whole-piece try restarts the walk at w 2100.49 and runs
   back round the loop on a guide of A's spine from there to w 0, the
   notch line and B's spine: 48 intervals of A's spine, 43.8 mm apart.
   Beside the closing point the outline turns tightly, and the guide
   interpolated through those samples lies 0.2 mm inside the rim on the
   top: 0.37 mm into the walk (w 2100.12) the contact on the side climbed
   to the rim itself (z = 1), the section's point on the side 0.2 from the
   guide, where the sphere of that distance about the guide's point
   touches the side. There the side's half of the chamfer's section
   (BlendFunc_Corde) has a singular system and no tangent. At 9.8e-5 that
   walk stopped there without a solution and the try failed ("no
   orientation"); at 1.76e-5 its solution was accepted and
   `BRepBlend_Walking::TestArret` asked for the tangent, which threw
   Standard_DomainError. The join rethrows that class (a broken invariant,
   mitcad#1986), so the whole chamfer failed before the join from the near
   end (A at w 2104.07, its start four widths back) was tried, the one
   that builds at 9.8e-5.
3. **The fix.** A's part of a chamfer's join guide is sampled at least as
   densely as B's part (48 intervals per forty sizes, at most 20000; on
   the plate some 6300 with the size 0.4): the guide follows the spine, the whole-piece
   try walks 68 points back round the loop on correct sections and fails
   past the notch (no orientation) as at 9.8e-5, and the join from the
   near end builds as there. The guide's parameter, its points' summed
   chord, now also matches the spine's length along the whole piece.
   Neither the section function nor the join's exception handling was
   changed: the stray guide was the error.
4. **Results** (the outline alone chamfered 0.4 x 0.2; volumes in boxes 6,
   2 and 1 across about the notch at S7772's place from z = 0.55, above
   the notch's floor):

   | Notch | Before | After |
   |---|---|---|
   | S7922's centre (1.76e-5) | throws (BlendFunc_Corde::TangentOnS) | one valid solid, bopcheck only the notched plate's V/E; 7.568013, 0.782528, 0.156373 mm3, the plate's chamfer less the notch at S7772's place 7.568014, 0.782528, 0.156373 |
   | S7772's centre (9.8e-5) | one valid solid | the same; box 6 7.568013 against 7.568014 (the 2 and 1 mm boxes fail on the notched plate itself) |
   | 0.24002 and 0.2401 along the outline | one valid solid | the same |

   The plate's chamfer less the notch at the 1.76e-5 place gives 7.595147
   in the 6 mm box, 0.027 more: that boolean's own error with the notch's
   floor vertex beside the seam (section 3739, item 3), not a difference of
   the chamfer.

Test: geometry.port.4923 (Tests above). MitCad's cli test of S7922 now
expects one body with the volume of the plate chamfered first and notched
after. Of the lab's shared set and OCCT's groups: see
opencascade-patch-tests.md, section 4923.
