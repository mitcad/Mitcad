# The .f3d import: notes on single rounds, part 4

Notes on single rounds of work on the corpus. Part 4: rounds 12 to 20 of
mitcad#343, and the later items (chamfers, deviating results, an assembly's
remaining fallbacks, a sketch solved within the tolerance). Part of the
[.f3d import](f3d.md) notes; the [import documents](../README.md#documents)
list the other topics.

Tests named below that no longer run (taken out on 27.12.2026, their reasons
in that change's commit): `cli.f3d_compare_booleans_probe`,
`cli.f3d_pin_foot_rounding`, `cli.f3d_straight_run_chamfer`,
`cli.f3d_tangent_cap_join`.

## Roundings left in three designs (round 12 of mitcad#343)

The roundings that still fell back in `5ef2dbd5`, `a9e82a9a`/`de7b8b9d`
and `6418ebb1`/`920a1cef`, each design imported alone with the failure
dump, every failing definition run through MitCad's dressup and OCCT's
fillet alone on the replay's body and on the history's stored body before
the item (its edges found there on the stored edges' curves). `a9e82a9a`'s
item 159 (Fillet37) is parametric and verified since round 4 (0580,
0581).

- **`a9e82a9a`, `de7b8b9d` item 17 (Fillet7, radius 1.5 on both rims of a
  ring 2.5 thick, cut by five notches): parametric, verified.** OCCT alone
  with the file's ten edges in the order the file lists them gives the
  stored body after the item (every new face on the file's, the change of
  volume within 5.5e-5 mm³); the dressup failed at four arc ends. No ball
  touches both planes, so the later of each arc's two roundings rides on
  the earlier one's contact line on the band (0016), and the file lists
  each arc's top edge first: the top roundings are whole and the blends
  meet 1.5 below the top. The dressup added its contours in the body's
  order of its edges, the bottom edge first; that bottom rounding was the
  whole one, and the riding top one failed at its arc's end. The contours
  now go to OCCT in the order the sets list their edges
  (`geometry/src/dressup.cpp`, `seed_order`; test
  `test_mitcad_fillet_of_both_rims_follows_the_order_of_its_edges`).
  Where that order does not build, they are tried once more in the body's
  order: `6418ebb1` item 45 (round 8's join over the boss strips) builds
  only when its join is walked from one of its two ends, which the body's
  order gives and the file's does not.
- **`5ef2dbd5` items 51 and 53 (Fillet5, Fillet7, radius 1 round the foot
  of a pin standing out of a wall): parametric, verified (port patch
  0911).** The arc at the pin's foot ends where the wall ends in a slot
  whose sides are tangent to the pin; at each end the wall's edge with the
  slot's side runs into the vertex tangent to the arc, and the side goes on
  tangentially from the pin across their common edge. The stored body cuts
  the rounding by the slot's side, which grows up to it (the side's edge
  with the pin prolonged by 1, the torus running on to both sides). OCCT's
  end state, decided from the faces' sides inside the tangent edge, came
  out OnDiff: the walk rolled on the wall's edge into the vertex (0770)
  and ended in a point there, 0.136 mm off the file's (on the replay's
  body an unorientable face). 0911 makes such an end OnSame where the
  tangent edge leaves the vertex behind the spine's edge (the face it
  shares with the spine's edge has a reflex corner there): on the stored
  body the change of volume within 2.4e-4 mm³ of the file's, every new
  face on the file's within 1e-5 mm; item 53 (the mirrored pin, with its
  end's rim) within 0.0074 mm³. Where the tangent edge leaves into that
  face (an earlier rounding coming in at the vertex, as at `5ef2dbd5` items
  62 and 63 and `a9e82a9a` items 44 and 186), the state is decided as
  before: an OnSame end failed in those corners. OCCT-only test:
  `geometry/tests/test_fillet_tangent_end_face.cpp` (fails without 0911).
- **`a9e82a9a` item 18 (Fillet8, radius 1.5 on both rims of the ring's
  outer band, two whole circles): parametric → fallback, following item
  17.** It was parametric on the file's body after item 17 (item 17's
  fallback brought it); on the stored body OCCT's fillet gives -759.80 mm³
  against the file's -759.79. On item 17's own result, which has the file's
  faces, OCCT's rounding whose blend rides on the other's contact line
  comes out with that blend's face reversed (its area -1617 mm², its wire
  not closed), and the dressup's other definitions give -844.38 mm³ (11 %
  off). The two bodies differ in how the band's circles run: the replay's
  start at 180 degrees (the vertex (-140, 0)), the bottom one clockwise
  about the axis and the top one counterclockwise; the file's start at 108
  degrees, both counterclockwise. The same failure with the whole body
  turned about the axis, and a synthetic disc 2.5 thick rounded on both
  rims with 1.5 builds at every seam angle and with its circles either way
  round, so the cause is not shown. Not traced further.

Not fixed, each failing on the history's stored body before the item as
well (kernel gaps, not upstream noise), unless said:

- `6418ebb1`, `920a1cef` item 37 (Fillet1, radius 2): three concave
  roundings along the intersection curves of three struts (cylinders),
  ending at a triangle 1 mm wide where the struts meet. The stored body
  consumes the triangle, and the three blends meet each other in edges 2.32
  long that run to one point, with no corner face. OCCT's ends find the
  triangle narrower than the blend ("the rounding's end does not meet the
  face at the end"). Needed: three roundings run on past their ends over a
  small face and cut by each other.
- `6418ebb1`, `920a1cef` item 44 (Fillet6, radius 0.5, the three struts'
  curves where a cylinder rounds the node): the node cylinder's seam ends
  at one rounding's end vertex, and the rounding's cap on that cylinder
  crosses the seam's line 0.31 past the seam's end; the cylinder face
  comes out with a wire not closed. The stored body runs the seam on to the
  cap (25.48 long against 25.05). Needed: the corner prolonging the seam of
  the face at the end past its end vertex (`PerformOneCorner`'s seam
  crossing takes only crossings on the seam's edge). The input's other
  invalid faces (slivers of 0.02 mm²) are the stored bodies' own.
- `6418ebb1`, `920a1cef` item 41 (Fillet3): 5 of its 11 edge references
  are lost in the file; with the 6 left OCCT's result lies within 0.002 mm
  of the file's faces but removes 6.56 against 7.52 mm³, and its wire
  self-intersects. Item 42 (Fillet4, eight edges between a plane and a
  B-spline face whose edges have tolerances up to 8.9e-3): the rounding's
  surface twists; the stored bodies there are themselves invalid.
- `a9e82a9a`, `de7b8b9d`: item 29 (Fillet13) and item 31 (Fillet16, 48
  edges) stop part of the way in the walk between two faces (one contour
  on the stored body, two and eight on the replay's); item 137 (Fillet34)
  stops where it rolls on an edge (mitcad#237's class); item 191
  (Fillet44, radius 10 on two short edges of a narrow plane) rolls on the
  plane's edges and both end corners fail ("no point on arc", "bouchon
  non ecrit"); item 99 (Chamfer7, two distances) not traced; item 33
  (Fillet17) has 16 of its 48 edge references lost in the file; item 156
  (Fillet36) builds 2.9 % off in volume with faces up to 0.063 mm off, a
  deviation the import dialog can keep (the owner's rule of 18.10.2026).
- `5ef2dbd5`: item 30 (Fillet4) stops in the walk between two faces; item
  38 (Fillet12) fails at a vertex of more than three sharp edges ("two
  faces met round the vertex share no edge"); items 85 and 86 (Chamfer1,
  Chamfer2) as in *Chamfers left after mitcad#240* and round 9; items 87,
  91, 92 and 93, which run on the stored bodies after items 85 and 86, fail
  in the walk, at a corner, with unorientable faces and in a rational
  section's weights (mitcad#239).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `a9e82a9a`, `de7b8b9d` 17 | 2 / 2 parametric, verified, inputs read (contours in the file's order) | |
| `5ef2dbd5` 51, 53 | 2 / 2 parametric, verified, inputs read (0911) | |
| `a9e82a9a`, `de7b8b9d` 18 | 0 / 2 (was parametric on the file's body after item 17) | the ride on item 17's result reverses the riding blend's face; not traced further |
| `6418ebb1`, `920a1cef` 37 | 0 / 2 | three blends over a consumed triangle, cut by each other |
| `6418ebb1`, `920a1cef` 44 | 0 / 2 | the cap crosses the seam's line past its end; the seam not prolonged |
| others listed above | 0 / 26 | kernel gaps on the stored bodies, losses in the file, a 0.06 mm deviation |

Designs, each imported alone (features parametric of all, before →
after; history states matching): `5ef2dbd5` 81 → 83 of 98 (55 → 57 of
67); `a9e82a9a` and `de7b8b9d` 183 → 183 of 199 (item 17 in, item 18
out); `6418ebb1` and `920a1cef` 41 → 41 of 50. Unchanged with the
contours' order and 0911: `db73863f` 135 of 145, `52ba7a15` 97 of 110,
`61526c66` 14 of 14.

## Roundings left after round 12 (round 13 of mitcad#343)

The roundings round 12 left, each design imported alone with the failure
dump, traced on the replay's body and on the history's stored body before
the item through OCCT's fillet alone and the dressup.

- **`a9e82a9a`, `de7b8b9d` item 18 (Fillet8, radius 1.5 on both rims of the
  ring's outer band): parametric, verified, inputs read (port patch
  0930).** The first deviation was not the bodies' but the direction of
  the band's circles: the replay's bottom circle turns about −z, its top
  one about +z, both from (−140, 0); the file's both turn about +z. No
  ball touches both flat faces, so the later rounding rolls on the earlier
  one's contact line (0016), and the two blends meet on that line, run the
  earlier spine's way; the later blend used it from its start to its end
  as if its own spine ran that way, and where the two spines run opposite
  ways its face came out reversed (−1617 mm²) with a wire not closed. 0930
  runs that side from the line's end to its start and turns the line's
  transition on the later blend's surface. On item 17's own result: valid,
  −759.8016 against the file's −759.79 mm³ in either order of the rims; the
  import matches state 16 within 1.4e-7. OCCT-only test `geometry.fillet_ride_against` (a
  disc whose rims' circles turn opposite ways; invalid without the patch).
- **`6418ebb1`, `920a1cef` item 41 (Fillet3): parametric, verified, inputs
  inferred** (5 of its 11 edge references are lost in the file; the 6 left
  match state 17 within 2.1e-5). OCCT's result failed the checker on pieces
  of input edges whose curves on their faces lie off their tolerance by as
  much as the input edges' own (the checker, sampling the whole input
  edges at other points, passed them). The dressup now widens the
  tolerance of such a piece of an input edge to its deviation where that
  is no larger than the input edge's own
  (`detail::widen_inherited_curve_tolerances`, test
  `test_mitcad_fillet_keeps_an_input_edge_s_own_deviation`); the faults
  left are the input's own slivers, away from the rounding.

Open, for round 14 (`6418ebb1`, `920a1cef` items 44 and 45, where the
roundings end at the node rod; done in round 14, below):

- Item 44 (Fillet6, radius 0.5 where the three bores' curves meet the
  rod) falls back. The rod's seam (a B-spline curve) ends at one rounding's
  end vertex; the rounding takes material off there, and the rod's face
  grows up to the corner's cut, which crosses the seam's line 0.31 past the
  seam's end. `PerformOneCorner` splits a cut at the seam only on the
  seam's edge or at its vertices, so the rod's face comes out with a wire
  not closed. Running the seam on along the face's own iso-line from the
  vertex to the cut builds it: the rod's face has the file's area (412.4848
  against 412.4839 mm²), every new face within 6e-4 mm of the file's, the
  remaining faults the input's own (with the widening above). With item 44
  parametric, though, item 45 runs on the replay instead of the stored
  state 20, and fails there.
- Item 45 (Fillet7, radius 0.5 on three pieces of the edge between a large
  torus and a plane that the rod interrupts; 2 of its 5 references are lost
  in the file). Item 43's faces there are the file's within 1.6e-4 mm (its
  contact curve on the rod; the file's own curve lies 9.3e-5 off its
  surfaces); the two differ in where item 43's torus has its seam (u = 0
  against the file's 0.54, through the rounding's end on the rod). Past the
  pieces' ends the contact on the plane runs onto item 43's torus, which
  wraps the rod's foot, and the roundings never reach the rod, the face
  that cuts them in the file's bodies:
  - On the stored body the torus's seam splits the walk of piece #2 past its
    end into lines at 18.6559, 19.1182 and 20.0791 (its spine 17.92 long);
    on the replay it is one line up to the plane's edge at 19.1182. Port
    patch 0077's `ChFi3d_CutSingularExtension` cuts that line at 18.0021,
    as its contact speeds up from 1.25 to 20.5 on the torus of radius 0.6,
    and leaves the line's end on the plane's edge, at the parameter found
    at 19.1182, 6.07 mm away: the corner then fails ("an edge at the
    vertex has no curve on a face"). On the stored body the lines past the
    seam start past the spine's end and are not cut. Without the cut the
    replay's walk is the stored body's.
  - Piece #0's start has the same stale end (6.55 mm off); without the cut
    its corner's cut on the face at the end is the one another corner
    already made there ("fillets have too big radiuses").
  - On the stored body piece #0's walk past its start jumps to a solution
    on piece #2's path (from −1.07 to −1.71, about 7 mm from its guide),
    which avoids those corners and gives the file's change within 0.068
    mm³: a success by accident.
  - Needed: the roundings ended where the rod cuts them, a face their
    contacts never reach (a new corner), and the end of a cut line no
    longer left on the arc found past the cut.

Not fixed, each failing the same way on the history's stored body before
the item (kernel gaps):

- `a9e82a9a`, `de7b8b9d` item 29 (Fillet13, radius 1.5, twelve edges): the
  slot's two side walls, strips 3.0 wide between the ring's cylinders of
  radius 112 and 115, rounded on both edges. The two roundings exactly fill
  each strip; the file makes each strip one torus (113.5, 1.5). Two of
  OCCT's four contours fail in the walk at 1.30 of 32.68 along their spine,
  where the strip ends at the slot's end cylinder.
- `5ef2dbd5` item 30 (Fillet4, radius 3): the rounding along a concave
  cylinder (radius 10) and a slot's profile, whose convex arc (radius 12)
  goes on tangentially into a concave inner corner of radius 1.25, tighter
  than the ball. The walk fails 0.13 before that tangent edge (2.93 of
  15.57); the file ends the rounding's piece on the arc in a point (a patch
  with a degenerate edge) and goes on with two more pieces onto the side
  wall: a rounding of a tangent chain through a corner tighter than its
  ball, which OCCT's walk does not do.
- `5ef2dbd5` item 38 (Fillet12, radius 2 on a line 13 long between a face
  2.2 wide and a strip 1.34 wide whose far side is a large torus): both
  ends are vertices of four edges, the bar's ends already rounded with 0.5
  (a cylinder and a torus are the faces at the end). OCCT's corner for one
  stripe at more than three edges fails ("two faces met round the vertex
  share no edge"); the file rolls the rounding over the strip onto the
  torus, which cuts it along most of its length and at the ends.
- `a9e82a9a`, `de7b8b9d` item 99 (Chamfer7, 1 on the bore's rim face and 2
  down its wall, the rim of radius 85 in two arcs): along the shorter arc
  the wall is 1 high above a ledge, and the file's chamfer runs over the
  ledge's edge and on down the wall below (a cone piece of 0.30 mm²);
  OCCT's chamfer fails on both bodies.
- `a9e82a9a`, `de7b8b9d` item 191 (Fillet44, radius 10 on two edges of a
  plane wall in a groove of radius 5): both ends fail ("the rounding's
  contact does not reach the edge at the vertex"); the file's rounding is
  four small pieces about 2 wide. Items 31 and 137 not traced further.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `a9e82a9a`, `de7b8b9d` 18 | 2 / 2 parametric, verified, inputs read (0930) | |
| `6418ebb1`, `920a1cef` 41 | 2 / 2 parametric, verified, inputs inferred (5 references lost in the file; widened inherited tolerances) | |
| `6418ebb1`, `920a1cef` 44, 45 | 0 / 2 (44 falls back; 45 parametric on the stored state, as before) | the roundings of 45 end at the rod, which their contacts never reach; 0077's cut leaves a stale end on the plane's edge (open, round 14) |
| `a9e82a9a`, `de7b8b9d` 29, 31, 99, 137, 191; `5ef2dbd5` 30, 38 | 0 / 12 | kernel gaps on the stored bodies, above |

Designs, each imported alone (features parametric of all, before →
after; history states matching): `a9e82a9a` and `de7b8b9d` 183 → 184 of
199 (119 → 120 of 145 built); `6418ebb1` and `920a1cef` 41 → 42 of 50
(17 → 18 of 25; the final body's volume within 5.3e-6 of the file's, as
before). Unchanged: `5ef2dbd5` 83 of 98, `db73863f` 135 of 145 (its final
body's deviation of 0.49 mm is the same with OCCT without 0930 and without
the widening), `52ba7a15` 97 of 110, `61526c66` 14 of 14.

## The roundings at the node rod (round 14 of mitcad#343)

Items 44 and 45 of `6418ebb1` and `920a1cef`, which round 13 left open,
with port patch 0931 back and the port's patches 0932 and 0933, traced on
the replay's body before item 45 through OCCT's fillet alone:

- **Item 45 (Fillet7): parametric, verified, inputs inferred** (2 of its 5
  references are lost in the file; the 3 pieces of the torus's edge with
  the plane match state 21 within 3.1e-6). The pieces' ends past their
  vertices run onto item 43's torus round the rod's foot, where 0077 cuts
  the walks before singular sections; the cut ends were taken up again
  from the cut (0932 ends them there). Each pair of ends at one of the
  rod's two strips is one blend in the file. Over one strip the contact
  on item 43's torus leaves it and comes back (round 8's join, which found
  no strip: the cut ends' contacts lie on no arc of it; 0933 finds it
  across an edge of the torus). Over the other the contact stays on the
  torus and the strip pokes through the blend: the file's face there has
  a hole bounded by a closed curve of 3.66 mm on the rod, which keeps a
  lens of 0.888 of its 2.26 mm². 0933 joins such ends as one piece over
  the whole strip, which `PierceBlends` holes. On the replay's body the
  rounding builds as the 3 pieces or with the strips' 2 edges, in every
  order of the contours (8 orders of the 5, 4 of the 3), within 0.0033
  mm³ of the file's change of 7.5193 mm³; before, two corners failed.
  OCCT-only test `geometry` (`test_post_foot_rounded_over_two_caps`, two
  sizes: a post's foot rounded over two caps that poke through it).
- **Item 44 (Fillet6): parametric, verified, inputs read** (0931, round
  13), now that item 45 builds on the replay after it.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `6418ebb1`, `920a1cef` 44, 45 | 4 / 4 parametric, verified (44 inputs read, 45 inferred: 2 references lost in the file) | |

Designs, each imported alone (features parametric of all, before →
after; history states matching): `6418ebb1` and `920a1cef` 42 → 43 of 50
(18 → 19 of 25; the final body's volume within 4.1e-6 of the file's,
5.3e-6 before; with 0931 alone item 45 ran on the replay and the final
body lay 2.2 mm off). Unchanged: `a9e82a9a` and `de7b8b9d` 184 of 199 (120
of 145 built), `5ef2dbd5` 83 of 98, `db73863f` 135 of 145 (its final body's
deviation of 0.49 mm as before), `52ba7a15` 97 of 110, `61526c66` 14 of 14.

## A key's edge rounded past its side (round 15 of mitcad#343)

The roundings round 14 left in `5ef2dbd5`, `a9e82a9a`/`de7b8b9d` and
`6418ebb1`/`920a1cef`, each design imported alone with the failure dump,
traced through OCCT's fillet alone on the history's stored body before
the item and on the replay's.

- **`5ef2dbd5` item 38 (Fillet12, radius 2): parametric, verified, inputs
  read (port patch 0940).** The edge is a key's top edge in a bore: the
  key's side B, a plane strip between the edge and the bore's wall C (a
  torus) across a concave crease, is 2.2 high in the middle and lower than
  the ball towards both ends, where B and C end at the key's end
  roundings of 0.5. The first deviation is in the walk, not at the
  corners where it failed: past the crossings 0.538 either side of the
  middle, where the ball's contact on B reaches the crease, OCCT's ball
  rolled on the crease (0011's obstacle), a ball that sticks out of the
  key's side, and the corners at the ends (four edges each) failed. The
  file's rounding is one cylinder tangent to the top and to B's plane all
  along, cut where the bore's wall runs through it; the wall grows over
  the strip up to that cut, and at each end the end rounding cuts the
  blend from where its junction with the wall, run on along its circle,
  meets the blend, down to the top. 0940 makes 0531's narrow-face
  computation take such a rounding (only across a concave crease) and lets
  the face beyond cut the blend's narrow side from the crossing on. On
  the stored body: valid, every new face on the file's within 1e-3 mm, the
  change -9.5996 against the file's -9.5954 mm³; in the import its faces
  lie on the file's within 0.01 mm but for the file's sliver of B (0.0024
  mm²) at one end, 0.020 mm off: the file's two ends differ (at the
  edge's start the wall grows up to the top and B keeps that sliver, at
  its end the end rounding cuts the blend), ours are alike. OCCT-only test
  `geometry.fillet_narrow_cut` (a key in a spherical hollow; with end walls
  invalid without the patch).
- Knock-ons in `5ef2dbd5`, item 38 no longer bringing the stored state:
  item 39 (Fillet13) rounds the file's edge of the blend and the wall at
  the edge's start, 7.041 long up to the top there; ours ends 0.35 mm
  shorter at the end rounding's cut, so its edges are found against
  history state 24 (parametric and verified as before, inputs inferred
  instead of read). Item 97 (Extrude5, the part of a cut across components
  that cuts nothing in this one) was skipped because the bodies before it
  were the file's state; item 37's corner faces up to 0.063 mm off (its
  verified result, within the deviation the owner accepts) now reach it,
  and a base feature brings the state (fallback). The final bodies are the
  file's as before.

Not fixed, each failing the same way on the history's stored body before
the item:

- `a9e82a9a`, `de7b8b9d` item 29 (Fillet13, radius 1.5): the tangent
  chain is the whole outline of a window's ceiling and floor, strips 3 wide
  between the ring's cylinders: convex along both arcs, concave round the
  window's ends, where the wall's ends are full-rounded (half cylinders of
  1.5 standing into the window). The chain changes from convex to concave
  at its tangent vertices; OCCT's inner contour fails in the walk. The
  file makes each strip one torus (113.5, 1.5) ended by the wall ends'
  half cylinders, which grow up to the tori's tubes. Needed: the chain cut
  where it turns concave, the roundings ended by the faces there grown up
  to them. Item 31 (Fillet16) rounds the same strips of the pattern's
  copies (its stored-state definition 16 edges of those faces), not traced
  separately.
- `a9e82a9a`, `de7b8b9d` item 191 (Fillet44, radius 10): the walk rolls
  on the wall's top edges as the file's four pieces do, but past the
  spine's start it runs on 3.07, rolling on two edges onto the wall beside
  the groove, its end points 5 mm past the vertex on no arc ("Corner
  OnSame: no point on arc"); the file cuts the blend there by the end
  plane and, for 0.14 mm past it, by that wall. The other end fails
  writing the cap. Needed: the run past the start ended where the faces at
  the end cut it.
- `a9e82a9a`, `de7b8b9d` item 137 (Fillet34, radius 9 in slots 19 wide):
  the slots' end edges 3.7 long fail in the walk rolling on an edge; one
  long edge alone gives an invalid shape at the slot's end, where a step
  of 6 by 2 meets it. Not traced further.
- `a9e82a9a`, `de7b8b9d` item 99 (Chamfer7, 1 on the rim, 2 down the wall):
  the spine is the whole rim (closed), which 0531's chamfer over a narrow
  face does not take. Along the short arc the wall is 1 high above the
  underside of a ledge; the chamfer's contact 2 down lies below it, in the
  air, and the file's cone is cut lengthwise by that underside (which
  keeps r ≤ 84.5) and near the arc's ends by a pocket's cylinder (a piece
  of 0.30 mm²). Needed: the narrow-face chamfer on a closed spine and a
  third kind of crossing (contact on the narrow face past it in the gap,
  the other contact in the face's material: the face cuts the chamfer
  lengthwise and keeps its part outside it), cut by several faces along
  the gap.
- `5ef2dbd5` item 30 (Fillet4, radius 3): the chain along a cylinder of
  radius 10 and a profile of arcs of radius 0.4, 1.25, 12, 1.25 and 0.4;
  OCCT's walk fails before the concave arc of 1.25, tighter than the ball,
  as in round 13.
- `6418ebb1`, `920a1cef` item 37 (Fillet1): the stored bodies before and
  after the item are invalid themselves; not traced further.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 38 | 1 / 1 parametric, verified, inputs read (0940) | |
| `5ef2dbd5` 39, 97 (knock-ons) | 39: parametric, verified, inputs inferred (read before); 97: fallback (skipped before) | the file's two ends of item 38 differ, ours are alike; item 37's accepted 0.063 mm reaches item 97 |
| `a9e82a9a`, `de7b8b9d` 29, 31, 99, 137, 191; `5ef2dbd5` 30; `6418ebb1`, `920a1cef` 37 | 0 / 13 | kernel gaps above |

Designs, each imported alone (features parametric of all, before →
after; history states matching): `5ef2dbd5` 84 → 85 of 98 (58 → 59
items matched; inputs 60 read and 3 inferred → 60 and 4; the final bodies
as before). Unchanged, item by item: `a9e82a9a` and `de7b8b9d` 184 of
199, `6418ebb1` and `920a1cef` 43 of 50, `db73863f` 135 of 145, `52ba7a15`
95 of 110, `61526c66` 14 of 14.

## A cut that changes nothing beyond the tolerance, and a chamfer's measured face (round 16 of mitcad#343)

- **`52ba7a15`: 97 of 110, not 95.** Round 15's 95 was an import without
  the design's reference designs: imported alone with them (the reference
  folder next to the file is found by itself), main 102ffd7b and 4010c8eb
  both give 97 parametric, 1 fallback (Mirror1) and 12 skipped; without
  them (`--no-references`, or the file copied without its folder) both give
  95, items 9 and 66 (Extrude1, cuts through all of the linked parts'
  bodies) falling back with "there are no bodies to extrude through". No
  change between rounds 11 and 15 dropped an item.
- **`5ef2dbd5` item 97 (Extrude5): skipped again, not a fallback.** It is
  the part of item 66's cut across components that falls in the bar's
  component. In the file its operation changes the bar's body by 0.063 mm³
  and 4 faces, its faces within 4.3e-3 mm of the state before: a few
  micrometres where the cutting tool grazes the body. None of its
  definitions touches the body, on the replay or on the stored state before
  it ("does not cut into any participant body"). Since round 15 the bar
  carries item 37's corner faces 0.063 mm off the file's (a verified result
  the owner accepts), so the bodies were not the item's state within the
  tolerance and a base feature brought the state in. Now an item whose
  states before and after agree within the geometric tolerance
  (`Importer::change_within_tolerance`: every solid paired in its
  component, the same or with its faces on the other's within the
  tolerance both ways, the sheets the same), on bodies the replay took as
  the state before it, is skipped with the bodies as they are ("the file's
  history shows no change by it beyond the geometric tolerance"), carrying
  what they carried. Test: `an_item_whose_change_stays_within_the_tolerance_is_skipped`.
- **A distance-and-angle chamfer's measured face from the edges'
  directions** (`5ef2dbd5` item 85, Chamfer1, the fin's root chamfered by
  a distance and an angle, the file's flag set). Its `flip` was taken against the first face of each edge's
  name, whose order follows the names (`E{F123:…|F142:end(…)}` on one
  replay, `E{F141:end(…)|F80:…}` on another): the same input gave the file's
  chamfer when the item before it was a base feature and one 8.6 % off when
  it was replayed, item 85 parametric only on the stored state. The file's
  flag (`isFlipped`, decoded per set) now picks the face against the file
  edge's own direction, as a two-distance chamfer's sides are
  (`Importer::decoded_sides`): not flipped, the face on its left; flipped,
  the other. A tangent chain takes its edges' majority, and sets whose
  chains differ are split. Item 85 builds the file's chamfer on both bodies
  (its state within 5.3e-6). The controlled models of a block chamfered by
  5 mm at 30° with the flag on and off (`c33814fe`, `8728caa3`) had their
  chamfers on the wrong face, taken only because the block's measures came
  within 8.3e-5; now each is its state within 2e-16. The other designs with
  distance-and-angle chamfers imported again keep every outcome
  (`98a29231`, `24523ade`, `eecf90bd`, `d498ea9d`).

The rest of `5ef2dbd5`, traced on the history's stored body before each
item (now: items 86, 87, 91, 92 and 93 fall back):

- Item 86 (Chamfer2, 0.263 at 45° on the fin's two top chains): fails on
  the stored body too, with the file's edges as two chains ("the distance
  may be too large"; before port patch 0940 a self-intersecting wire). The
  sides are not the cause (45° on faces at right angles). Not traced
  further.
- Item 87 (Fillet27, radius 0.2): OCCT fails two contours on the stored
  body ("cannot end the rounding at a vertex where more than three sharp
  edges meet").
- Item 91 (Fillet20, radius 0.3 round the bar's outline on both sides): the
  corner's computation gives no result on the stored body.
- Item 92 (Fillet21, radius 0.3 on both rims of an arch-shaped slot through
  the bar): the first deviation is the file's own. The stored body's slot
  wall steps by 4.3 µm at the rims' ends: two plane strips 14 by 0.0043
  (0.0596 mm²) join walls 0.0043 apart. OCCT's result has the file's 190
  faces but the side plane comes out with a broken wire (area −642 mm²
  against 689) and the strip at the chain's end with none. The import's
  collapse of strips narrower than the tolerance (mitcad#299) does not take
  it, as the strip stands for a step between parallel walls, not for a
  crease. In the file the rounding runs on across the step and ends 0.12
  below it in a corner (tori of 0.079 mm²). Needed: the step taken as one
  wall within the tolerance, or OCCT's end across such a step.
- Item 93 (Fillet22, radius 0.5): OCCT fails the rounding's computation
  along its chain on the stored body (one faulty contour; mitcad#322 listed
  it among the rational sections' weights).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `52ba7a15` 97 of 110 | confirmed on 102ffd7b and 4010c8eb | 95 only without its reference designs |
| `5ef2dbd5` 97 | 1 / 1 skipped as before (its change 4.3e-3 mm) | |
| `5ef2dbd5` 85 | 1 / 1 parametric on the replayed body, verified | |
| `5ef2dbd5` 86, 87, 91, 92, 93 | 0 / 5 | kernel gaps on the stored bodies; 92: the file's 4.3 µm step |

## A chamfer that hung in the kernel (mitcad#495)

`98a29231` (also `24523ade`) item 31, Chamfer1: the feet of four round
bosses (radius 7.5, 13 long) under a plate chamfered by 13 on the plate's
underside. Without `--hang-limit` the import never returned; with it the
item fell back as hung. Traced with the import's trace (each definition is
now named before it is evaluated, [*Time limit, stop and hangs*](f3d-performance.md#time-limit-stop-and-hangs)), the
replayed body before the item from the dressup dump
(`MITCAD_IMPORT_DRESSUPS_ITEMS` naming item 27, the last item before it
that changes the body), and a probe outside the repository sampling the
stack on a timer:

- **Where it hung:** not in the chamfer itself. OCCT's chamfer returned an
  invalid result in 0.1 s; the dressup healed it (`healed`,
  `ShapeFix_Shape`), and `ShapeFix_IntersectionTool::FixIntersectingWires`
  never returned on one boss's bottom face: two arcs of the boss's rim in
  two wires of that face met end to end, their intersection was a segment
  of no length at the common vertex, and the edges were "cut" there and
  intersected again for ever (`CutEdge` reported a trimmed circle cut
  though it cuts only trimmed lines). Port patch 0942 makes `CutEdge`
  report a cut only where it made one; the repair then goes on (with it
  alone the definition fails at once with "an invalid shape").
- **Why the result was invalid:** two of the bosses stand under the
  plate's corners, rounded with 20 about the bosses' axes, one side of
  each corner slanted (tangent to the arc). The chamfer's contact on the
  underside (radius 20.5) runs 0.5 beyond the outline round the corner and
  along both sides (port patch 0142's gap, cut by the chain of the faces
  beyond, which grow down to the cone). The bosses' seams, the closed
  spines' starts, lie just before the gap, so the gap is long and ends
  towards the spine's end; its last crossing's parameter on the boss's
  circle was taken a period early (-0.286 for 5.997), and the last piece
  ran more than once round the circle (the bottom face's rim in arcs over
  four wires, the cone's seam a tolerance of 58 mm). Port patch 0941 takes
  the crossings in the period that follows the piece before the gap. Each
  boss alone on the replayed body: two built right before, the other two
  +618 and -733 mm³ off and invalid; now all four are the file's.
- **On the file's stored body before the item** (state 18): OCCT's
  chamfer, with the bosses' feet found by their geometry, did not hang
  there before either (its repair returns). With the patches the two
  bosses above build there too, but the result is invalid at another boss,
  whose gap crosses the plate's edge exactly at the boss's seam: the
  crossing lies 1e-7 mm before the spine's start (on both bodies), and the
  stripe is split at the start, leaving a piece of that length; on the
  stored body its parameter on the boss's circle is 1.3e-8 rad off the
  seam (1e-15 on the replayed body), and the boss's bottom face gets edges
  back and forth over those 1.3e-8 rad. Not fixed: the replay builds and
  verifies, so no retry on the stored state is made.

Item 31 is now parametric and verified on the replayed body (its change
of volume +25112.5803 against the file's +25112.5808 mm³, the change
difference within the tolerance), and the import returns without a hang
limit. The items after it replay on the chamfer's result instead of the
file's state 19; their outcomes are unchanged (item 33, Fillet3, falls
back as before, its note now that the rounding's surface and the face at
its end do not intersect, before that the surface twists).

The designs of mitcad#343, each imported alone once with the patches
(parametric / fallback / skipped of all items; before: round 16's, on
main 904963b8):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `98a29231`, `24523ade` | 79 / 4 / 5 of 88 (item 31 hung) | 80 / 3 / 5, item 31 parametric and verified, no hang limit | as before (2.7e-8) |
| `52ba7a15` | 97 / 1 / 12 of 110 | same | as before (2.2e-5) |
| `5ef2dbd5` | 85 / 6 / 7 of 98 | same | as before (8.0e-7) |
| `a9e82a9a`, `de7b8b9d` | 184 / 8 / 7 of 199 | same | as before (1.1e-6) |
| `6418ebb1`, `920a1cef` | 43 / 5 / 1 (+1 partial) of 50 | same | as before (4.1e-6) |
| `db73863f` | 135 / 2 / 8 of 145 | same | 4.5e-4 |
| `61526c66` | 14 of 14 | same | 1.6e-5 |
| `4d3c4d1b` | 33 / 2 of 35 | same | 3.8e-7 |
| `eecf90bd`, `d498ea9d` | outcomes kept in round 16 (no counts) | 101 / 7 / 12 of 120 | 4.8e-7 |

`eecf90bd` and `d498ea9d` have another item the kernel does not finish:
item 50 (Fillet7, radius 1 on ten edges) runs on in OCCT's corner of more
than three edges (`PerformMoreThreeCorner`, the plate surface's projection
of a boundary curve, `ProjLib_CompProjectedCurve`), with or without these
patches (the patched files are not on that path); the corpus's hang limit
(600 s) gives it its state, as before. Not traced further here.

Left from the synthetic cases: the boss's seam inside the gap, in its
piece along the corner's arc (seams from 200 to 240 degrees in the test's
geometry), gives an invalid result with and without 0941: the piece across
the spine's start is split there, and its part after the start keeps its
parameters on the boss's circle a period on.

## Rounding ends at a pillar's halves, over a consumed sill and at a wall's step (round 17 of mitcad#343)

Each item traced with the dressup dump and OCCT's fillet alone on the
replayed body before it (a probe outside the repository):

- **`a9e82a9a` item 29 (Fillet13, radius 1.5 on a window's floor and
  ceiling in a ring wall 3 thick):** the pillars' full-rounded ends at
  the rounding's ends are each two half cylinders of one surface, split
  where the window's other edges end. OCCT's corner cuts a rounding's end
  by one face at the end and fails across the two halves; the stored
  bodies have each end as one face. The dressup's second tries now go on,
  after the merged edge pieces, with the faces of one surface that meet
  along an edge at the selected edges' vertices joined as well
  (`merge_edge_pieces` with faces, `geometry/src/dressup.cpp`). Every new
  face on the file's within 2e-6 mm, the change of volume -60.7576
  against the file's -60.7451 mm³. Test (`geometry`):
  `test_window_floor_rounded_up_to_pillar_ends_in_halves`.
- **Item 31 (Fillet16, the same rounding on four windows of a circular
  pattern, 48 edges):** a sill's two roundings, each half the wall's
  thickness, take the sill away, their contacts on it along each other at
  the wall's middle. OCCT took them for roundings too big for the face, or
  left the sill as a sliver of no area, depending on the copy. Port patch
  0950: valid, every face on the file's within 2e-6 mm, -243.0297 against
  -243.0189 mm³. Test: `geometry.fillet_consumed_strip`.
- **Item 33 (Fillet17):** before, 16 of its 48 edge references were lost
  on the replayed body; on items 29's and 31's results its edges are
  found against the history's state 187, and the item is parametric and
  verified.
- **`5ef2dbd5` item 92 (Fillet21):** round 16 found the file's 4.3 µm
  step in the slot's wall. The stored bodies end the rounding at the
  section through the step's vertex and close it with a quarter torus
  (both radii 0.3): the ball turns on about its contact's end point until
  it lies in the wall's plane, cut by the stepped-back wall. Port patch
  0951 builds that end. On the body before the item: the file's 190
  faces, every face on the stored body's (distance 0 both ways), -1.7315
  against -1.7477 mm³; the item is parametric and verified. Test:
  `geometry.fillet_step_end`.

Left, each at its first deviation:

- **`5ef2dbd5` item 91 (Fillet20, radius 0.3 round the bar's outline):**
  the rounded edge's faces (the wall and item 30's blend) come tangent at
  its end vertex, their normals 0.037 rad apart 0.04 mm before it and
  0.0037 rad at it. The walk stops 0.04 mm short, where its contact on
  the blend reaches the rounded edge itself (the section 0.011 wide). A
  vanishing end is taken within 0.02 of the radius only (0.006 mm), so the
  corner goes to the intersection at the end, whose plate fails
  (`GeomPlate_BuildPlateSurface::ProjectCurve`). The file's blend ends in
  a point at the vertex. Needed: the walk on to the vertex, or the end
  taken as vanishing where a contact runs onto the rounded edge.
- **Item 93 (Fillet22, radius 0.5):** the chain runs round two vertical
  corners rounded with 0.3, less than 0.5; the walk round a corner's
  cylinder fails in its approximation (`StoreData`), the ball's centre
  having to turn about the corner's axis at a negative radius. The file
  builds a torus and a vertex blend there. Needed: a set-back vertex
  blend.
- **Item 87 (Fillet27, radius 0.2 on the fin's top edges):** at the vertex
  where both faces change at once (a cone and the cylinder of the fin's
  top to a B-spline sliver and the extrusion surface of the top, the
  chain kinked), the next piece's first section is not found
  (`PerformFirstSection` reframed on both faces): the side contact there
  still lies on the face before. In the file the sliver keeps a part, the
  contact passing from the cone over it to the next cone.
- **Item 30 (Fillet4, radius 3, concave, over B-spline faces):** the walk
  stops before the piece's end without reaching an arc, twice
  (`ComputeData`'s check that the walk got far enough); the same on the
  stored body. Not traced further.
- **Item 86 (Chamfer2):** OCCT's chamfer fails on the replayed and the
  stored body; not traced further (round 16).
- **`a9e82a9a` item 191 (Fillet44, radius 10):** the rounded edges lie at
  the foot of a wall face only 0.86 high; the ball's contact on the wall's
  plane lies above its top. The walk starts 5.28 past the chain's start
  (the corner: "Corner OnSame : no point on arc") and ends on arcs 1.2 and
  2.0 from the end vertex ("OneCorner : bouchon non ecrit"). The file's
  blend is cut by the top face and the end faces.
- **Item 137 (Fillet34, radius 9):** at the edge's end vertex, where more
  than three edges meet among small step faces, the walk ran past the
  vertex to the top face's edge 2 beyond it; the intersection at the end
  does not find the face it looks for and stops at its limit of 15 faces
  ("the max number of faces reached").
- **Item 99 (Chamfer7, two distances):** OCCT's chamfer fails on the
  closed chain over a narrow face; not traced further.
- **`6418ebb1` item 37 (Fillet1):** the stored bodies before and after
  the item are themselves invalid (slivers away from the item), so the
  item cannot be checked against them; the rounding of three blends over
  a consumed triangle fails in OCCT. Not fixed.

The designs of mitcad#343, each imported alone once with port patches
0950 and 0951 and the face join (parametric / fallback / skipped of all
items; before: round 16's, on main 904963b8):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `5ef2dbd5` | 85 / 6 / 7 of 98 | 86 / 5 / 7, item 92 parametric and verified | as before (8.0e-7) |
| `a9e82a9a`, `de7b8b9d` | 184 / 8 / 7 of 199 | 187 / 5 / 7, items 29, 31 and 33 parametric and verified | as before (1.1e-6) |
| `6418ebb1`, `920a1cef` | 43 / 5 / 1 (+1 partial) of 50 | same | as before (4.1e-6) |
| `db73863f` | 135 / 2 / 8 of 145 | same | as before (4.5e-4) |
| `52ba7a15` (with its reference designs) | 97 / 1 / 12 of 110 | same | as before (2.2e-5) |
| `61526c66` | 14 of 14 | same | as before (1.6e-5) |
| `4d3c4d1b` | 33 / 2 of 35 | same | as before (3.8e-7) |

## A rounding vanishing on its own edge (round 18 of mitcad#343, `5ef2dbd5` item 91)

`5ef2dbd5` item 91 (Fillet20, radius 0.3 round the bar's outline on both
sides, 22 edges), traced with the dressup dump and OCCT's fillet alone on
the replay's body before it (items 88 to 90 replayed on item 87's
fallback) and on the history's stored body before it, which fail and
build alike:

- **First deviation.** On each side the outline's chain runs along item
  30's concave rounding (radius 3), which goes on tangentially into a
  corner rounding of 0.4 tangent to the side plane: at the chain's end
  vertex V the rounded edge's two faces come tangent and the blend
  vanishes. The stored faces meet only within the edge's tolerance
  (1.5e-3): a gap g between faces at an angle a moves the line where they
  meet sideways by g / a, and the ball's contacts, 0.3 a / 2 from that
  line, reach the edge itself where a² = 2 g / 0.3. At all four ends the
  walk's contact on item 30's rounding met the rounded edge 0.014 to 0.042
  short of V (sections 0.004 to 0.011 wide) and the walk stopped. An end is
  taken as vanishing only within a hundredth of the radius (0.003), so the
  corner went to the intersection at the end, whose plate failed (one
  vertex); each tangent chain alone gave an invalid shape. The file's
  blend ends in a point at V.
- **Fix (port patch 0961).** Where a lone stripe's contact ends on the
  spine's own edge into a vertex where its faces come tangent, its section
  no wider than sqrt(2 R tol) of that edge and both contacts within the
  radius of the vertex, the end is put at the vertex; the blend between
  the stop and the vertex is narrower than that section (0.011 here, the
  closing piece within half of it of the true blend). The blend's B-spline
  surface is bent to the vertex with its contact curves, so that the end
  needs no tolerance as wide as the stretch left (0.04: the dressup's check
  of inflated vertex tolerances took that for a corner left open). On both
  bodies: valid, the file's 174 faces, every face on the stored body's
  after the item within 0.004 mm both ways; the import verifies the
  item (its new faces and the file's within 0.01 mm). OCCT-only test
  `geometry.fillet_vanishing_own_edge` (a tower's corner and foot rounded
  on a slab flush with its side, the foot's torus moved 0.0002 to 0.001 off
  the side within its edges' tolerance; the fillet fails without 0961).
- **Item 92 (Fillet21) on item 91's result (port patch 0962).** With item
  91 replayed, round 17's rim rounding meets the 4.3 µm wall step with the
  wall on the blend's other side (the faces' order changed); 0951's torus
  is then reversed in u, and its cut by the stepped-back wall, computed on
  the reversed torus, failed: the side plane's wire came out broken (area
  −642 mm²). The cut is now computed on the torus as built and its curve
  mirrored onto the reversed one: valid, every face on the stored body's
  within 0.004 mm; parametric and verified, inputs read.
- **Item 95 (Fillet24, radius 0.2 on the walls' edges below the step).**
  With 0951's end built on both sides, it got quarter tori at both its
  ends 0.04 off the file's; the stored bodies run that rounding on across
  the step, cutting the recess's 4.3 µm, until item 92's torus cuts it.
  0962 takes the pivot only where the recess ends in a strip back to the
  wall (0951's case); here item 92's rounding ends it, and OCCT runs the
  blend on as before: the file's 229 faces, every face of the result on the
  file's within 4.3e-4 mm (before, one end's torus 0.04 off as well). Test:
  `geometry.fillet_step_end` (0951's cases with the body's faces in the
  reverse order; a second rounding below the step after the first above
  it).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 91 Fillet20 | 1 / 1 parametric, verified, inputs read (0961) | |
| `5ef2dbd5` 92 Fillet21 | 1 / 1 parametric, verified, inputs read (as before; now on item 91's result, 0962) | |
| `5ef2dbd5` 95 Fillet24 | 1 / 1 parametric, verified, inputs read (as before) | |

The two designs, each imported alone with port patches 0961 and 0962
(parametric / fallback / skipped of all items; before: the same branch
without them, round 17's port):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `5ef2dbd5` | 86 / 5 / 7 of 98 | 87 / 4 / 7, item 91 parametric and verified (history states matched 60 → 61) | as before (8.0e-7) |
| `a9e82a9a` | 187 / 5 / 7 of 199 | 186 / 6 / 7: item 44 (Fillet19) cut by the item's 60 s, see below | as before (1.1e-6) |

`a9e82a9a` item 44 is the same rounding as before (its first definition
agrees, with the same corner faces up to 0.077 mm off), but the imports
ran while the machine's load stood at 35 to 43 (a release build and other
agents): that definition took 9.5 to 19.6 s against 4.1 s in the run
before, and the second, which before failed after 8.4 s, was cut by the
item's time (60 s) at 19 to 23 s; the item had taken 35 s before. The
chains of that definition build the same with and without the patches
(the first alone on the body before it: the same result).
## Round 18 of mitcad#343

### An underside outline rounded past corners tighter than the ball (`5ef2dbd5` item 93)

Item 93 (Fillet22, radius 0.5 on five edges): the underside of the bar's
end, a plane, rounded along its outline of a side wall square to it, a
corner rounded with 0.3, a front wall leaning 15 degrees over it (its edge
with the underside acute), a second corner and the other side wall. Traced
with the dressup dump and OCCT's fillet alone on the replayed body and on
the history's stored body before the item (a probe outside the
repository); both failed the same way.

- **The first deviation** is before `StoreData`, where round 17 saw it
  fail: no ball of radius 0.5 rolls round a convex corner of 0.3, its
  centre would have to turn back about the corner's axis. OCCT walked the
  chain over the corner's arc anyway; the walk ran backwards there and its
  approximation threw when it was stored. The stored body after the item
  stops both walls' roundings (cylinders) where their axes cross, at the
  ball touching the underside and both walls, and closes each corner with
  a vertex blend and a torus: the vertex blend (a cubic B-spline of 0.245
  mm²) runs from that ball's contact with the underside, a point, along
  both roundings' ellipses to an arc of the corner's radius in the plane
  of the ball's centre; the torus (major radius 0.2, minor 0.3, about the
  front rounding's axis) turns the corner's cylinder from the front wall's
  direction to that plane, meets the side wall along an arc of radius 0.2
  and cuts the corner's cylinder along its section through the front
  rounding's contact. The vertex blend is the ellipses' family about the
  ball's centre: each of its sections through the centre square to the
  underside is the quarter ellipse from the contact point to the arc.
- **Port patch 0970** builds that construction: a contour is split at
  such an arc into contours that end there, and each corner gets the
  exact vertex blend (a rational biquadratic patch, tangent to both
  roundings) and the torus as corner patches; an obtuse wall is left as
  before. A second fault surfaced at the split contours' ends: OCCT's
  analytic rounding of a contour's last edge dropped all its pieces where
  no contact runs into a face at that end, and the side's rounding was
  walked as a B-spline that the end face at the outline's far end then
  cut into an invalid face; such pieces are now kept, as at a contour's
  first end. On the stored body before the item: valid, the file's 197
  faces, every face on the stored body's within 0.002 mm both ways, the
  change of volume -1.5382 against the file's -1.5432 mm³ (0.33 %). OCCT-
  only test: `geometry.fillet_tight_corner` (a block's bottom outline past
  front corners of 0.3, the front wall square and leaning 15 degrees, and
  a whole outline: the material taken within 1e-6 mm³ of the integral
  where the walls are square; the leaning wall's fillet fails without the
  patch).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 93 | 1 / 1 parametric, verified, inputs read (0970) | |
| `5ef2dbd5` 94, 95 (after it) | 2 / 2 parametric, verified, on item 93's result instead of the stored state | |

The designs, each imported alone once with port patch 0970 (parametric /
## A groove's rim rolled over a strip and cut at a notch's walls; a slot's rounding round a wall's end (round 18 of mitcad#343)

Items 191 and 137 of `a9e82a9a` (also `de7b8b9d`), each traced with the
dressup dump and OCCT's fillet alone on the replayed body before it and on
the history's stored body (a probe outside the repository).

- **Item 191 (Fillet44, radius 10): parametric and verified (port patch
  0990).** A groove of radius 5 runs under a slot's end wall, whose face is
  left a strip 0.86 high between the groove and two concave roundings of 9
  (item 137's) and the ceiling; the groove passes through a notch in the
  wall's 1 mm thickness. The rounded edges are the groove's rim on the strip
  across the notch. The ball's contact on the strip lies above it, so the
  ball rolls on the strip's top edges (the roundings' end sections and the
  ceiling's edge) in four pieces, as the file's; the walk was the file's.
  The first deviation was at both ends: past them OCCT walked on with the
  groove's contact run off onto the wall beside the notch and failed both
  corners. The stored bodies keep the rolling blend up to where its ball
  comes tangent to the rounding of 9 (0.026 mm before OCCT's walk ended at
  one end), run its surface on along its tangents and cut it by the wall
  beside the notch, by the notch's wall and by the rounding's surface, which
  grow up to the cut (the rounding by 0.0056 and 0.135 mm). 0990 builds that
  end. On the body before the item: valid, every face on the stored body's
  within 1.6e-4 mm both ways, the material in a box round the rounding
  207.3352 against the stored body's 207.3360 mm³ (the same on the stored
  body before the item). OCCT-only test: `geometry.fillet_rolled_end_cut`
  (fails without the patch).
- **Item 137 (Fillet34, radius 9, concave, on the ceiling edges of two
  slots' walls in both copies of a pattern): not fixed.** The two edges along
  one side wall build; the two along the other fail at their end vertex,
  where the 1 mm wall the rounding runs along ends at a foot 6 wide that the
  rounding's section (9 wide) overhangs. OCCT walks the rounding on past the
  vertex: its contact on the ceiling runs on to the edge of a block 2
  beyond, its contact on the wall stops at the wall's end edge. With no edge
  to prolong, the corner goes to `PerformIntersectionAtEnd`, which walks
  round the vertex along the ceiling's edges from the block's edge to find
  the faces at the end; that walk can only come back to the vertex round the
  ceiling's whole outline, and stops at its guard of 15 faces ("the max
  number of faces reached"). Raising or removing the limit would not help:
  the faces it would collect lie away from the end. The stored bodies end
  the cylinder in the foot's plane where the foot covers the section and
  beyond it revolve the end section about the wall's end edge: a torus with
  both radii 9 over 264 degrees (the ball touching the ceiling and that
  edge), most of it inside material, which fills the corners of the gaps
  round the wall's end and is cut by nine faces (the foot's sides, the wall's
  other side, the next wall across a gap of 0.89, a block's three faces and
  the ceiling along tangent arcs). Needed: a corner that sweeps the end
  section about the end edge and trims the swept blend against body faces
  away from the vertex, through thin walls, which OCCT's corners (cut by the
  faces round the vertex) do not do.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `a9e82a9a`, `de7b8b9d` 191 | 2 / 2 parametric, verified, inputs read (0990) | |
| `a9e82a9a`, `de7b8b9d` 137 | 0 / 2 | the end revolves about the wall's end edge, cut by nine faces away from the vertex; no such corner in OCCT |

The designs, each imported alone once with port patch 0990 (parametric /
fallback / skipped of all items; before: round 17's):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `5ef2dbd5` (with its reference designs) | 86 / 5 / 7 of 98 | 87 / 4 / 7, item 93 parametric and verified; the others' outcomes the same | 1.1e-6 (8.0e-7 before: item 93's own 0.005 mm³) |
| `a9e82a9a` | 187 / 5 / 7 of 199 | same (falling back: items 99, 123, 137, 156, 191) | as before (1.1e-6) |

### `5ef2dbd5` item 87: a fin's top edges rounded over slight creases

Item 87 (Fillet27, radius 0.2 on a fin's top edges, 12 edges): the fin's
top is an arc and a straight part; along the arcs its sides are chamfered
(items 85 and 86, on the stored state), and slivers join the chamfers to
the straight part's sides. Every face meets the next at a crease of one to
five degrees (normals within the tenth of a radian OCCT's fillet takes for
tangent), and both faces of the rounding change within a few micrometres
of one section, the chain kinked by about a degree and a half there. The
file's edges are the arcs' and the straight parts'; short sliver edges lie
between them. Traced with the dressup dump and OCCT's fillet alone on the
replayed body before the item (the stored state: items 85 and 86 fall
back), five causes, each hidden behind the one before:

- **The chains stopped at the kinks** (`StopChainsAtTurns`, port patch
  0180): each selected edge became a contour of its own, ending at a
  vertex of four sharp edges where the corner failed ("cannot end the
  rounding at a vertex where more than three sharp edges meet", rounds 16
  and 17). A contour now runs on over an edge not asked for that leads
  tangentially to an edge asked for.
- **The first walk after the arc's torus failed at once**, round 17's
  first deviation (`PerformFirstSection`): the torus ends 0.0007 short of
  the arc's end, the walk's guide started with that 0.0007 of the arc, the
  spine's kink was turned within it, and the guide carried on before its
  start (where the section's reframing looks) ran off the spine by
  millimetres. The guide is now built from a stretch of the arc before it.
- **The walk onto the straight top stopped** at a kink of a degree: the
  top holds the spine's end vertex, so it was taken for the face at the
  end (port patch 0750); a face of the spine's own edges is not.
- **Both faces change at one section**: the contact on the chamfer side
  leaves its face 0.004 mm before the top contact reaches the top's next
  face, but with that face's 1.4 degree crease the ball touching it sits
  0.003 mm further back, so the walks overlapped and a side contact lay
  off its face. Where one contact crosses onto a tangent face and the
  other lies within ten times the approximation tolerance of such an edge
  ahead, both change at once, the section starting on both arcs.
- **The sliver's concave crease of five degrees** into the side cone: the
  ball cannot pass its contact across it; it turns about the crease's
  edge for some 0.1 mm along the spine. OCCT went on as over a tangent
  edge and its walk on the cone started 0.096 mm further on, the gap
  closed by edge tolerances of 0.1 mm (the result valid, its volume 2 to
  19 mm³ off). Now the ball rolls on the crease's edge from the ball
  before until it touches the cone, the blend bordering the face whose
  part beside the crease stays.

All in port patch 0980. On the replayed body before the item: valid, the
dressup's result with every new face on the stored body's within 0.0083
mm and the stored body's within 0.0024 mm of the result's, the change of
volume -0.2909 against the file's -0.2888 mm³. The file's own result ends
the arc's torus past the kink and extends a sliver's surface over the
straight part's start; ours runs one rounding through, within those
distances. OCCT-only test `geometry.fillet_concave_crease` (a box's top
front edges rounded where the front turns outward by 3 and 5 degrees about
a slanted crease; the fillet fails at a vertex without the patch).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 87 | 1 / 1 parametric, verified, inputs read | |
| `5ef2dbd5` 88, 89, 90 (on item 87's result) | 3 / 3 parametric, verified (90: inputs inferred, as before) | |

The designs, each imported alone once with port patch 0980 (parametric /
fallback / skipped of all items; before: round 17's, on the branch
`343-r17`):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `5ef2dbd5` | 86 / 5 / 7 of 98 | 87 / 4 / 7, item 87 parametric and verified | as before (8.0e-7) |
| `a9e82a9a` | 187 / 5 / 7 of 199 | same, item by item | as before (1.1e-6) |

Item 90 (Fillet25) now runs on item 87's result instead of the stored
state: verified as before, its geometric check noting seven of the file's
new faces (0.8 % of their area) up to 0.044 mm off at its corners.
| `a9e82a9a`, `de7b8b9d` | 187 / 5 / 7 of 199 | 188 / 4 / 7, item 191 parametric and verified, every other item as before | as before (1.1e-6) |
| `5ef2dbd5` | 86 / 5 / 7 of 98 | same, item by item | as before (8.0e-7) |

## A fin's top chamfered over slight creases; a rounding past a concave corner tighter than its ball; an outline's rounding again (round 19 of mitcad#343, `5ef2dbd5` items 86, 30 and 91)

Each item traced with the dressup dump and OCCT's chamfer or fillet alone
(and MitCad's dressup) on the replay's body before it and on the history's
stored body (a probe outside the repository).

- **Item 86 (Chamfer2, 0.263 at 45 degrees on both top chains of the fin
  1 thick): parametric and verified (port patch 1000).** Each chain is an
  arc and a profile's spline stretch in turn, whose top faces meet at the
  chain's vertices in concave creases of 1.4 and 2.2 degrees, and the side
  strips between the top edges and the root's chamfer (item 85, a walked
  B-spline on the replay, a cone in the file) are narrower than the
  chamfer along the spline stretches (0531's case, mitcad#263). The first
  deviation was at the first crease: 0980's turn about a concave crease
  (a rounding's ball cannot pass it) took the chamfer's piece after the
  arc's analytic one for a blend rolling on the crease's edge, which
  chamfers do not have, and the chamfer threw before any piece was made,
  on both bodies ("the distance may be too large"). A chamfer's contact
  passes such a crease; the file's result does too (its arc's cone ends at
  the vertex's section and the next piece starts on the next top face).
  With that, the computation again over the narrow strip's surface threw
  in 0671's cut of an analytic chamfer to the spine's end, which asked
  about the spine's edge on the unbounded strip; and on the replay the
  root's B-spline, grown up to the chamfer along its sections, ran past
  its surface's bounds (17 of 82 in its parameter), where the import's
  geometric check (`analysis_boundary_distances`, projections kept to the
  bounds) found the file's root cone 0.138 mm off the result, which lay
  on it. 1000 lets a chamfer pass the crease, keeps 0671's cut to the
  spine's edge's own faces, and continues a face's B-spline surface past
  its bounds where the face grew past them (the edges' curves stored again
  with it). On both bodies before the item: valid; on the stored body the
  file's 124 faces, every face of the file's on the result within 3e-4 mm
  and the result's on the file's within 1e-3 mm; in the import its new
  faces and the file's lie on each other within 0.01 mm, the change of
  volume 2.5 % off the file's (the replay's root chamfer, a B-spline,
  measured by its faces). Items 87, 88, 89 and 90 (roundings of the fin)
  now run on item 86's result instead of the stored state: each
  parametric and verified as before. OCCT-only test
  `geometry.chamfer_crease_strip` (a fin's tip, a line and a cubic turned
  up from it by 2 and 4 degrees, chamfered along both, the side whole and
  narrowed by a foot chamfer whose face is planar or a B-spline; fails
  without the patch).
- **Item 30 (Fillet4, radius 3, concave): not fixed, the file's corner is
  its kernel's own construction.** The rounded chain runs where a wall
  stands on the bar's horizontal rod (a cylinder of radius 10 about x):
  the wall's plan is arcs of 0.4 (convex), 1.25 (concave), 12 (convex),
  1.25 and 0.4, tangent in turn. The first deviation is OCCT's walk into
  the concave arc of 1.25, tighter than the ball: the ball's centre would
  run round it at a radius of 1.25 - 3 < 0, and the walk fails 0.13 before
  the arc's end (rounds 13 to 17), on the stored body as well. The ball
  that touches the arc of 12, the arc of 0.4 and the rod at once has its
  centre at (±4.540, -4.297, 45.270) and touches the rod at P (±4.5444,
  -3.3039, 42.4384). In the file each blend runs on past that ball: the
  one along the arc of 12 until its contact on the wall reaches that
  arc's end (its ball's centre at height 45.414), the one along the arc of
  0.4 likewise (45.667), both ending on the rod at P; the arc of 1.25 is
  cut at height 45.667. Between them two B-spline faces close the corner:
  a triangle of 3.74 mm² with its apex at P (a degenerate edge), bounded
  by a curve on each blend (on the blends within 8e-5 mm, but no section
  of them, not planar, not linear in their parameters) and by a circle of
  radius 1.25 tangent to the wall of 12 at the first blend's end, tilted
  to meet the second blend; and a strip of 0.68 mm² from that circle to
  the arc of 1.25. The triangle's middle lies 0.2 mm inside both blends'
  balls (above both blends), so neither the two blends cut
  by each other nor a rolling ball's corner (the ball at the three faces,
  a sphere, and the ball rolling up the wall's vertical corner) is the
  file's: those patches are 13 % of the item's new area each side, beyond
  the 2 % a corner patch may be off. Needed: that corner's construction,
  which the stored body shows only as fitted surfaces; building a
  look-alike would be a substitute construction. (Built since mitcad#1371:
  the corner is the concave arc's own rolling ball, rolled on between the
  roundings; see *A rounding past a concave corner tighter than its ball*
  below.)

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 86 Chamfer2 | 1 / 1 parametric, verified, edges read by their names in the file (1000) | |
| `5ef2dbd5` 87, 88, 89, 90 (on item 86's result) | 4 / 4 parametric, verified, as before | |
| `5ef2dbd5` 30 Fillet4 | 0 / 1 | the corner past the concave arc tighter than the ball is the file kernel's own patch (above) |

- **Item 91 (Fillet20, radius 0.3 round the bar's outline, round 18's
  0961): parametric and verified again (port patch 1001).** On main
  962006e9 it fell back, where round 18's branch for it had it parametric:
  that branch did not have 0980, and the bundle that merged round 18's
  four branches did not import this design. Bisected on OCCT's fillet
  alone with the item's definition: with the port's patches up to 0970 it
  builds on both bodies (the stored body's 174 faces, -2.2689 mm³), with
  0980 every one of its four chains fails in the walk, on the replayed
  and on the stored body. Of 0980's five changes, its guide built from a
  stretch of the next edge (where a walked piece ends a hair past the
  start of the next edge, at which that edge's analytic piece starts)
  is the cause: each chain's walked first piece, from the vertex where the
  blend vanishes, ends 0.018 past the next edge's start, and the guide
  took a stretch of 0.136 of that edge. The edges go on tangentially
  there (2e-6 rad), so there was no turn to keep out of the hair, and the
  guide, approximated across the vertex, passed its end 1e-5 mm and
  5e-4 rad off the spine's point and tangent, where the analytic piece's
  section is; the walk's first step from that section failed. 1001 takes
  the stretch only where the spine turns at that vertex by more than a
  thousandth of a radian (item 87's kinks are a degree and a half). Item
  91 builds as with 0961 alone; items 86, 87 and 93 stay parametric and
  verified; items 92 to 95 run on item 91's result as before round 18's
  bundle. With every item from 84 on now replayed, the bar's final body
  carries the corner deviations those verified items keep (items 87 and
  90: faces up to 0.053 mm off at the fin's top corners), 0.078 mm³
  (9.8e-6 of its volume) where item 91's fallback had brought the stored
  state back before. The reference design `99ef321f` gains its item 21
  (Fillet31, the same outline's rounding on the bar's other part):
  parametric and verified, 17 → 18 of 24. No OCCT-only test: the hair
  comes from the next edge's analytic piece starting 0.018 past the
  vertex on the design's faces, which no synthetic body reproduced; the
  design's item is the check (0980's own case, item 87, still builds).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 91 Fillet20 | 1 / 1 parametric, verified, edges read by their names in the file (1001) | |
| `5ef2dbd5` 86, 87, 93 together | 3 / 3 parametric, verified | |
| `99ef321f` 21 Fillet31 | 1 / 1 parametric, verified (was a fallback) | |

The designs, each imported alone once with port patches 1000 and 1001,
built through vcpkg (parametric / fallback / skipped of all items;
before: main 962006e9 with its port):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `5ef2dbd5` (with its reference designs) | 88 / 3 / 7 of 98 (history items matched 62; reference `99ef321f` 17 / 5) | 90 / 1 / 7, items 86 and 91 parametric and verified, every other item as before (matched 64; reference 18 / 4) | the bar 9.8e-6 (3.6e-7 before, see above), the others as before |
| `a9e82a9a` | 188 / 4 / 7 of 199 | same, item by item (falling back 99, 123, 137, 156) | as before (1.1e-6) |

## A bore's rim chamfered over a pocket; moved faces; a rounding's end at a torus' seam (round 19 of mitcad#343, `a9e82a9a` items 99, 123 and 186)

Each item traced with the dressup dump and OCCT's chamfer or fillet alone
(and MitCad's dressup) on the replay's body before it and on the history's
stored body (a probe outside the repository). The same items in
`de7b8b9d`, the same design, follow.

- **Item 99 (Chamfer7, 1 on the top and 2 down the wall of a bore's rim of
  radius 85 in two arcs): parametric and verified (port patch 1010).** A
  pocket from below breaks through the bore's wall and ends 1 under the
  top, so along the shorter arc the chamfer's contact 2 down the wall lies
  in the pocket all the way. OCCT's analytic pieces give the longer arc
  one piece and the shorter arc none; the faces round the gap (the
  pocket's side, its ceiling, the side) were to cut the blend over it, but
  the search for the edge after the gap never went back to the gap's own
  first edge on the closed rim, and the chamfer failed. 1010 lets that
  search go round the closed spine. On the body before the item: valid,
  every face on the stored body's within 2e-6 mm both ways, the change of
  volume -522.6458 against the file's -522.6452 mm³. OCCT-only test
  `geometry.chamfer_rim_cutout` (a disc's rim in two arcs over a pocket,
  either arc first, the seam at either corner; fails without the patch).
- **Item 123 (MoveFace2, faces of a body moved by a translation): parametric
  and verified (the new `move_face`).** Moved faces fell back to the stored
  body: MitCad had no such operation. The decoder now reads a move face's
  faces (named, found in the history at the item's place) and the rigid
  matrix of its transform input, and the import gives one `move_face` per
  body ([reference/face-features.md](../../model-api/src/reference/face-features.md#move_face), *move_face*): the moved
  faces keep their surfaces, moved, and their neighbours extend or shorten
  along their own surfaces up to them (`geometry/src/move_faces.cpp`).
  Tests: `moved_faces_come_in_as_a_move_face` (`src/tests.rs`),
  `move_face_moves_faces_by_a_rigid_motion` (mock kernel),
  `geometry/tests/test_move_faces.cpp` (OCCT).
- **Item 186 (Fillet43, three roundings in turn): parametric and verified
  (a healing fix and port patch 1011).** With item 99 parametric, item 186
  ran on a replayed body for the first time, and failed twice:
  - The input body had been changed by an earlier item's dressup, a breach
    of the rule that operations leave their inputs alone. A dressup's
    failed try is healed on a copy of the body (`ShapeFix_Shape`), but the
    copy shared the input's curves on surfaces, and healing moves those in
    place (a wire on a periodic surface by whole periods): a torus of the
    input was left with p-curves a period apart, an invalid face. The input
    check compares handles, not the curves' values, so it did not see it.
    A copy that is healed now gets p-curves of its own first
    (`detail::own_pcurves`, `geometry/src/history.cpp`; used in
    `dressup.cpp`'s healing and strip collapse). Test `test_own_pcurves`
    (`geometry/tests/test_input_check.cpp`).
  - A pocket's top rim rounded with 1 up to an earlier rounding's torus
    (a bore's rim rounded with 0.5) whose parametric seam lies at the
    rounding's end vertex: at that end the contact runs past the torus'
    edge and its point on the torus came out a period beyond the face's
    domain, so the intersection at the end was walked the long way round
    (a curve of 3.3e6 mm and a body of 1e12 mm³ that the checker took for
    valid). 1011 takes that end in the period next to the other end. On
    the replayed and the stored body: valid, -7.525 and -7.615 mm³ at the
    seam end (the other end -7.618 and -7.512), every face of the three
    roundings on the stored body's within 9e-4 mm both ways. No synthetic
    body reproduced the end past the face's edge at the seam.

`a9e82a9a`: 190 parametric, 2 fallbacks (items 137 and 156, as before), 7
skipped of 199, each run alone with its reference folder; the final bodies
as before or closer to the file's.

## A drafted peg's corners rounded down to a block's walls (round 20 of mitcad#343, `52ba7a15` item 37)

Item 37 (Fillet6) of `52ba7a15` fell back on main f1cae0d2 ("the geometry
kernel's computation of the rounding along edge … fails"), where round 17
had it parametric and verified. Traced with the dressup dump and OCCT's
fillet alone (and MitCad's dressup) on the replay's body before the item,
with TKFillet built from the port at each patch from 0951 on and with the
dressup's healing (`detail::own_pcurves`) switched off.

- **The cause: port patch 0980 (round 18), not round 19.** The design was
  last imported in round 17; with the port's patches up to 0970 the item
  builds, with 0980 it fails, and 1000, 1001, 1010, 1011 and
  `own_pcurves` change nothing (the item's input is the same body, its
  stored state 2.2e-9 mm off). Of 0980's five changes, the turn about a
  concave crease (`StartSol`) is the one.
- **The case.** The item rounds the four corner edges of a square peg with
  0.5. The peg's sides are drafted by 3 degrees; 4 below the plate it
  hangs from, it runs into a block whose walls go on straight down from the
  peg's sides there (concave creases of 3 degrees), and whose vertical
  corners item 36 rounded with 0.4. So the peg's sharp corners poke out of
  those cylinders down to 6.2355 below the plate, where the corner edges
  end on them. In the file's result the rounding ends at the creases: the
  block's walls and its corner cylinders grow up to where they meet the
  rounding (to 3.841 and 3.447 below the plate), and the corner below goes.
- **First deviation.** The contacts of the corner's analytic piece (a
  cylinder between the two planar sides) reach both creases at one
  section. Before 0980 OCCT took the walls for the sides continued (their
  normals within a tenth of a radian) and rolled the ball on down the
  block's corners, rounding them with 0.5 where the file keeps 0.4: the
  material taken 1.127 against the file's 0.932 mm³, the corner faces 0.04
  mm off, which the import's check accepted as corner faces (round 17).
  With 0980 the ball turned about both creases' edges at once and the
  fillet failed, on all four corners.
- **Fix (port patch 1020).** The walls are faces at the end as port patch
  0750 has them (a contact's kink into a face at the spine's end, which
  cuts the blend), but they hold no vertex of the spine: they go on
  smoothly into the corner's cylinder, which holds the corner edge's end
  vertex. Such a face now counts as a face at the end too, where a walk
  ends on the crease and, for a corner edge running from the block up,
  where the walk after the analytic piece starts there. On the replay's
  body before the item: valid, the material taken 0.931662 against the
  file's 0.932227 mm³, every face of the result within 1.4e-4 mm of the
  file's body after the item and the file's within 8.2e-5 mm of the
  result. In the import: parametric and verified, its faces on the file's
  within the tolerance (no corner faces off). A face beyond the crease that
  holds the end vertex itself stays the walk's where a piece starts there:
  0980's fin top (`5ef2dbd5` item 87, its stored body) failed at its corner
  when it was taken for a face at the end. OCCT-only test
  `geometry.fillet_crease_into_end_walls` (the peg on its plate and block,
  drafts of 3, 4 and 5 degrees, the corner edges either way along the
  corners: valid, the block's corner cylinders from its foot up past the
  creases, the material taken within 1e-3 mm³ of the peg rounded alone
  with the block carried on up into it; with 0980 and without the patch
  the fillet fails, before 0980 it rounds the block's corners).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `52ba7a15` 37 Fillet6 | 1 / 1 parametric, verified, edges read by their names in the file (1020) | |
| `5ef2dbd5` 87 Fillet27 (0980's case) | 1 / 1 parametric, verified, as before | |
| `52ba7a15` 34 Mirror1 | 0 / 1, as before | its result is not in the file's history |

The designs of mitcad#343, each imported alone with its reference folder,
TKFillet built from the port with 1020 (parametric / fallback / skipped of
all items; before: main f1cae0d2):

| Design | Before | After | Final bodies |
|---|---|---|---|
| `52ba7a15` | 96 / 2 / 12 of 110 | 97 / 1 / 12: item 37 parametric and verified, every other item as before | as before (2.2e-5) |
| `5ef2dbd5` | 90 / 1 / 7 of 98 | same, item by item (reference `99ef321f` 18 / 4 of 24 as before) | as before (9.8e-6) |
| `a9e82a9a`, `de7b8b9d` | 190 / 2 / 7 of 199 | same, item by item | as before (6.0e-7) |
| `db73863f` | 135 / 2 / 8 of 145 | same, item by item | as before (4.5e-4) |
| `6418ebb1`, `920a1cef` | 43 / 5 / 1 of 50 | same, item by item | as before (4.1e-6) |
| `61526c66` | 14 / 0 / 0 of 14 | same | as before (1.6e-5) |
| `4d3c4d1b` | 33 / 2 / 0 of 35 | same, item by item | as before (3.8e-7) |

## Chamfers left after mitcad#240 (mitcad#263)

The import chamfers item 4 of mitcad#263 left after port patches 0380 and
0381, imported again by content id with the dressup dump
(`MITCAD_IMPORT_DRESSUPS`, `MITCAD_IMPORT_DRESSUPS_ITEMS` for the items
before them), each failing definition run through OCCT's chamfer alone on
the replay's body and on the history's stored body before the item (its
edges found there by their geometry).

**A post's foot chamfered beyond the plate's outline** (`db73863f` item
122, Chamfer1). A concave chamfer of 6.688 round the foot of a post of
radius 10 on a plate whose outline (arcs of radius 16 and notches) lies
inside the cone's contact circle (radius 16.688) but for the notches'
corners, which it passes exactly. The replay's body is the stored state
(the item before falls back), and OCCT fails the same way on both. The
import's retry on the foot circle merged from its two arcs got as far as
the analytic cone cut by the outline's faces (port patches 0055, 0071,
0142), which grow up to it; two things failed there, both fixed in OCCT:

- the intersection of the cone with two of the notches' side planes kept
  only a piece of no length of the hyperbola (port patch 0480,
  `GeomInt_LineConstructor`): the planes are parallel to the cone's axis
  and square to its seam's direction, which the cone's seam missed by
  8.6e-9 rad, so the hyperbola crossed the seam twice far away and the
  parts outside those crossings were dropped;
- the piece over the notch holding the post's seam, the spine's start, ran
  across that start, and the topological build kept the post's cylinder
  whole (port patch 0481 splits the piece there).

Now parametric: its change of volume 1701.2022 against the file's
1701.1995 (1.6 · 10⁻⁶), every face as in the stored body. OCCT-only test:
the post beyond a square plate in `geometry/tests/test_chamfer_overflow.cpp`.
The design imported again: features parametric 120 → 121 of 145, inputs
read 69 → 70, the final bodies within 4.3 · 10⁻⁸ of the file's as before;
`5ef2dbd5` and `52ba7a15` unchanged (77 of 98, 92 of 110). (A first form
of 0481 split every piece over the start of a closed spine; the torus of
`db73863f` item 106, a rounding over such a gap, then had its seam moved
and the rounding of item 107 along its edges failed: only a piece whose
line crosses its face's seam there is split now.)

**A fin's top edges chamfered wider than its end face** (`5ef2dbd5` item
86, Chamfer2). A chamfer of 0.263 at 45 degrees on both top chains of a
fin 1 mm thick whose end faces are strips 0.24 mm wide on average (between
the top edges and the contact of the root's chamfer, item 85, a concave
cone round the base's torus): the chamfer's contact on the end face lies
beyond it, on the root's cone, along most of each chain. The replay's
body is the stored state within 2.7 · 10⁻⁵ (the root's chamfer is a
B-spline where the file has the cone, 0.006 mm² apart); OCCT fails the
same way on the stored body: the walk reaches the strip's far edge and
would roll on it, which chamfers do not implement ("PerformSurf Not
Implemented"). The bodies stored in the file have no chamfer face along
the profile's extrusion curves: there the root's cone is extended up to
the fin's top face; along the two arcs, where the strip is wider than the
chamfer, the chamfer is a cone and strips of the end face 0.05 mm wide
remain. Walking the chamfer on with the end face's surface unbounded (as
patch 0160 does for roundings over a rim) builds the blend, but the root's
cone does not cut it between its contacts (the contact on the extended
plane lies inside the material under the cone), so no existing overflow
path gave the file's result. Two more things kept it from the file's: the
walked stretches' guide was deformed up to 0.11 mm off its edges by the
tangents of the cones beside it (the chamfer 0.18 wide mid-stretch), and
at the vertex where the chain stops at a turn the walk past it made a
patch the file does not have.

Fixed in OCCT (port patches 0530, 0531): a chamfer's guide takes those
tangents only near its ends (0530); a chamfer whose contact leaves a
narrow face is computed again with that face unbounded and cut by the
faces beyond it, which grow down to the chamfer's other face, and a chain
stopped at a turn (now also for chamfers, `StopChainsAtTurns`) ends in the
blend cut by the face beyond the crease (0531). On the stored state the
result has the file's 124 faces, their areas within 0.003 mm² in all.
OCCT-only test: the fin's tip chamfered wider than its side strip in
`geometry/tests/test_chamfer_overflow.cpp` (four forms, the volume from
the sections within 1e-4). Now parametric and verified (its faces on the
file's within 0.01 mm). The design: 77 → 78 of 98 imported without its
reference copies; with them, item 85 (Chamfer1) falls back as on main
(its measured face resolves differently there, with the same input), so
77 of 98 with item 86 parametric.

**A chamfer of a fillet's corner** (`52ba7a15` item 61, Chamfer5). Not a
chamfer case: the import's only definition is its guess against the
history ("edges found against ASM history state 36"), and the body
deviates from the file's before it. The first deviation is item 38 (Fillet7, on the stored
state: item 37 falls back), verified within the volume tolerance but with
OCCT's corner patches of 0.900 mm² where the file's are 0.666 mm² (the
roundings beside them 15.21 against 15.46 mm²); item 60 (Fillet9) then
builds corner patches the file does not have, and the guessed edges (0.17
mm, between those patches and the rounding) do not exist in the file.
Not fixed here (the fillet corners' shapes). (Round 11 of mitcad#343
found the item failed in the file instead, its definition failing on the
file's exact state too: *A chamfer that names the rounding's operation
before it*, below.)

| Item (content id) | Achieved / target | Cause of the gap |
|---|---|---|
| `db73863f` 122 Chamfer1 | 1 / 1 parametric, verified | |
| `5ef2dbd5` 86 Chamfer2 | 1 / 1 parametric, verified (0530, 0531) | |
| `52ba7a15` 61 Chamfer5 | 0 / 1 | upstream: the corner patches of item 38 and item 60 differ from the file's; the edges are a guess (since round 11 of mitcad#343: failed in the file, skipped) |

## Results that deviate from the file's, kept at import (mitcad#379)

An item whose decoded definition builds a result that is not the file's
takes the file's bodies, as before (*Matching rules*, [*Fallback*](f3d-fallbacks.md#fallback)). That
result is not thrown away unmeasured any more (`core/import-replay/src/deviations.rs`):

- While the item's definitions are tried, the first decoded definition
  (not a guess) that builds a result the history does not take is
  recorded (`Importer::record_deviation`), nothing more: most items then
  find their state with a later definition. Where none does, the item's
  note (and the deviation's `reason`) names why that result was not
  taken first, then what the other definitions said (`decoded_cause`,
  mitcad#1926: a rounding that built in 14 s, 8 % off the file's change,
  was noted only as out of time, from the guesses tried after it). Where the kernel failed the
  decoded rounding or chamfer, a definition that builds with some of its
  edges only (the same size, a guess of the history's) is recorded the
  same way, with the edges it leaves out (`missing_edges`).
- Where the item takes the file's bodies in the end, the recorded
  definition is built again on the bodies before it and measured against
  the file's states (`Importer::deviation_now`): the volume it adds or
  removes against the file's change for it, the largest distance of its
  new faces from the state after it and the share of their area farther
  than the geometric tolerance (the file's new faces against its result
  the same), each side against the bodies the other side changed, at up
  to 8 points a face and 600 a side (1–2 s on the large bodies of
  `db73863f`; measuring every face of every body took up to 175 s), and
  the volumes of the bodies it changed against the stored ones. The
  item's report entry gets `deviation` with those numbers, and the end of
  the import gives the faces of the design where it deviates (those of
  the stored geometry standing in for it on which the file's faces off the
  result lie) for the application to select.
- With `Options::accept_deviations` naming the item (the application's
  dialog *Keep Deviating Results?*, `mitcad-cli import-f3d
  --accept-deviations`), the definition is added again and kept,
  parametric and `verified` false, with `accepted_deviation` and a note.
  Each body it changed carries an `Offset`: what it changed of the body
  against what the file's operation changed of it (volume, area, first
  moment of volume and face count; a difference the body carried before,
  an earlier item's approximation, stays as the replay has it). Every
  comparison with the history takes the body's measures with that offset
  taken off (`Importer::current_bodies`, and the measures of definitions
  evaluated ahead), so an item after it is checked by its own change; its
  new faces are measured against the file's state as any item's. A later
  item that does not give its state there takes the file's bodies, and the
  base feature that brings them replaces the deviated body (its offset
  goes with it; undone with the document's undo). The final comparison
  does not replace a body that carries an offset.

Tests: `src/tests/deviation_tests.rs` (mock kernel: listed by default;
kept, the item after it replays on it and the final body keeps the
deviation; a later item whose change is not the file's brings the file's
body back); `cli.import_f3d_deviation*` on a synthetic design
(`test_exchange --write-f3d-deviation`: a cube whose ASM history bevels an
edge, `mitcad_f3d::testdata::bevelled_cube_history_blob`, with its
timeline as a dump whose rounding of that edge removes 8.58 mm³ where the
file's bevel removes 20; an external dump whose items carry the file's
result numbers names the history's operations as the file's own design
does); `tools/ui-import-deviations-test.sh`.

On `db73863f` (*An assembly's remaining fallbacks* below) kept with
item 88: the rounding stays parametric with -246.51 mm³ against the
file's -225.30 (+9.4 %), its new faces up to 0.121 mm off (4.1 % of their
area beyond 0.01 mm), and the items after it replay on it.

## An assembly's remaining fallbacks (mitcad#379)

`db73863f` (145 items in 7 components: a housing, a plug screwed into
it, a nut and a tool; `f3d.corpus_designs`) imported by itself with the
trace, its final bodies the file's exactly before and after. Each item
that did not come in parametric, traced to its first deviation:

- **Thread1 (item 96), now parametric.** The modelled thread's angle is
  measured where the history's states show its groove (`thread_angle`,
  the file's axis pointing down). The states hold every component's
  bodies, and the housing's internal thread lies round the plug's in the
  same place: their union filled the groove (19 % of a pitch empty at the
  pitch radius instead of half), no angle was found, and the thread built
  at angle 0 came out turned against the file's (the same volume, its
  centre 0.08 mm off). Only the bodies of the thread's own component are
  looked at now: the angle is found (half of each pitch empty at all four
  angles) and the thread gives its state.
- **Fillet7 (item 109), now a fallback.** The rounding after that thread,
  of the plug's end edge, continues along the thread's helical edge in
  the file. On the stored thread (the fallback before) its one edge gave
  the state; on the modelled thread the edge's tangent chain takes the
  helical edge, and the rounding along it stops where it rolls on an edge
  of a neighbouring face (the edge overflow, mitcad#121); with its one
  edge alone it changes 35.53 mm³ against the file's 37.11, a corner face
  0.054 mm off. A candidate to keep (*Results that deviate*).
- **Extrude3 (item 93).** Its profile record names one curve the sketch
  no longer has (the sketch was edited after the item: its only curve
  now is the projected circle of radius 30 round it; the file's cut, a
  circle of radius 27.5 judging by the ring it leaves, is not in the
  file). No region of the sketch is its profile; the note says so now
  (`features::profile_curves_gone`). Not to be built from the history's
  faces (a substitute). No record of the file keeps the curve
  (mitcad#389): the profile names it by its ids (`crv_primary_id` 136),
  and of the design stream's objects that carry such ids (every one looked
  at, also those no sketch lists, `mitcad-f3d-inspect attrs <file>
  crv_primary_id`) none is of that sketch: the two with the same id are
  curves of two other sketches, and the sketch's own container lists only
  the projected circle. The item stays skipped with its note; nothing is
  left to recover.
- **Revolve4 (item 132).** The triangle revolved about Axis1 lies where
  the file's sketch puts it (the axis through the sketch's origin, the
  sketch's frame the file's), and the file's cut removes 151.90 mm³ from
  the housing round its threaded bore, changing five faces: a cone of
  158 mm², two B-spline faces of 1190 mm² (the bore's thread flanks), a
  cylinder of 486 mm² and a plane of 1439 mm². On the history's stored
  body before the item, OCCT's section of the revolved triangle (768.66
  mm³) with the body finds those five faces (four edges, 362.6 mm), yet
  its cut changes the body by -0.05 mm³ and its common is the whole
  triangle (768.66 mm³), with or without a fuzzy value up to 1e-3; points
  of the triangle classify mostly outside the body. The boolean keeps the
  wrong sides of the faces it split (the thread's B-spline flanks among
  them): a kernel fault, on the replay's body ("does not cut into any
  participant body") as on the stored one (`--retry-bodies replace`). What
  is needed: OCCT's classification of the split faces fixed for these
  flanks. **Now parametric (mitcad#389):** the flanks were not the cause.
  The body's four cylinders round the bore (its thread's crest among
  them, one face running 3.4 turns) are stored as cones of a half angle
  of 1e-13 rad, their apexes 1e14 mm away; OCCT's intersection of the
  revolved triangle's cone with such a face found no curve (with the
  face as the cylinder it is, the circle), so the cut's section missed
  the crest and the split faces could not be classified. Cones whose half
  angle is zero within the angular precision (1e-12 rad) are now read as
  cylinders (`convert.rs` `cone_half_angle`, `brep_import.cpp`): on the
  stored body the cut then removes 151.913 mm³ (the file 151.904) and the
  item builds its state.
- **Fillet1 (item 120).** A rounding of radius 10 of a circle's concave
  edge (a boss of radius 10 on a face 20 wide each side) adds 852.7 mm³ in
  the file; OCCT's rounding of the same edges (the replay's body is the
  state's within 3.1e-5) removes 1924.6: it rolls over the edge's faces
  onto the walls beyond (7 faces changed, the file's 3; its new faces up
  to 2.06 mm off). The edge overflow (mitcad#121).
- **Plane1 (item 11), partial.** Offset 5 mm from a face of another
  component's body (an O-ring of the housing's component), in the nut's
  component, just after a captured position moved the nut 10 mm. During
  the replay the offset plane comes out at 53.43 (the face taken where the
  nut is at its stored transform), the file's at 43.43, while the
  occurrences at that point are where the file has them (the nut 10 mm
  up, the trace lists them); the same definition added to the imported
  design at that point of the timeline (opened again, marker after the
  captured position) gives 43.43, and so does it on one thread. So the
  link's move is lost when the import adds the plane, not in the inputs;
  where in the model's evaluation is not found. **Now parametric (mitcad#389):**
  the import put the plane into the component of the face it is offset
  from (`def_component` counted the linked body as the plane's own), where
  its link's target (the nut's occurrence) does not lead: the link fell
  back to the face's own path and moved the face by nothing. A
  construction plane's linked bodies no longer count, as an extrusion's
  objects and a sweep's bodies do not.
- **Sketch14 (item 140), partial.** Its four linked curves (two lines,
  two fixed splines) are where the sketch's plane cuts the body, not
  projections of edges (their ends 3.8 and 4.7 mm from any edge of the
  replay): kept as fixed reference geometry; one coincidence the file's
  own positions keep only within 7.2 µm is left out. **Now projections
  (mitcad#389):** they are not section curves but the boundary of the
  thread's root face projected onto the plane through the thread's axis:
  two lines, its end edges seen edge on, and two splines, its helices of
  5 turns, which the replay's thread splits into an edge per turn. A
  linked curve now becomes the projection of an edge of any kind (a
  B-spline seen edge on projects to a line) or of a chain of edges end to
  end (`linked.rs` `chains`; the model's `Projection::chain`, the pieces
  joined into one B-spline), where every point of the pieces' projection
  lies within the geometric tolerance of the curve (here 6e-9 mm for the
  lines, 8.1 µm for the splines) and the sketch's regions stay those of
  the file (with the points the file holds on a curve on it). The
  coincidence of the profile's corner with a spline is still left out:
  solved with it the corner moves 1.3 µm, beyond the sketch's tolerance
  of 0.1 µm; the item stays partial for it. **Now parametric (mitcad#396):**
  the corner lies on the replay's spline within 4e-8 mm; the solver's start
  on the spline moved it (*A sketch solved within the geometric tolerance*
  below).
- **Sweep1 (item 9):** unchanged, the known sweep over itself (*Sweeps*).
- **Fillets** (items 27, 74, 75, 88, 121, 133, 137, 142, 143): see the
  table. Imported with `--retry-bodies replace`, each was tried again on
  the history's stored bodies before it and failed there the same way:
  not noise of the items before, the kernel's. Item 137's three edges the
  file's references resolve are exactly the three edges its state lost
  (lengths 5.32, 5.32 and 5.10; its fourth reference is lost in the
  file): they are the file's edges, and OCCT fails on them.

| Item | Class | Cause |
|---|---|---|
| 27 Fillet4 | rounding end (mitcad#343, mitcad#236) | the roundings along the thread's edges end where the rounding's end does not meet the face at the end |
| 74 Fillet1 | corner (mitcad#343) | three roundings meeting at a corner of the housing: invalid (unorientable), each alone fails |
| 75 Fillet2 | rounding end (mitcad#343) | an edge at the vertex has no curve on a face the corner takes it on; the faces are the stored ones of item 74's fallback |
| 88 Fillet6 | corners (mitcad#343) | the rounding is the file's but at three corners: three of the file's new faces of 234.8 mm² each lie up to 0.063 mm off (5.8 % of the new area, more than the 5 % corner patches may hold), five of OCCT's up to 0.123 mm; the change 8.6 % off. A candidate to keep |
| 121 Fillet2 | edge overflow (mitcad#121) | the chain of ten edges stops where it rolls on an edge of a neighbouring face |
| 133 Fillet7 | rounding end / corner (mitcad#343) | the walk round the vertex at the end does not come back to the rounding; with both edges the corner finds two faces with no common edge; alone, invalid shapes |
| 137 Fillet5 | rounding end (mitcad#343) | the corner's computation gives no result; the rounding along the concave edge fails |
| 142 Fillet5 | rounding on a thread's edge (mitcad#343) | invalid (unorientable) along the edges of a cut face with the thread's face |
| 143 Fillet6 | rounding end (mitcad#343, mitcad#236) | the rounding's surface and the face at the end do not intersect; the faces are the stored ones of item 142's fallback |

Imported again by content id (items parametric / partial / fallback /
skipped; final bodies 6 / 6 the file's exactly, before and after):

| | Before | After |
|---|---|---|
| default | 122 / 2 / 14 / 7 | 122 / 2 / 14 / 7 (Thread1 parametric, Fillet7 109 a fallback) |
| `--accept-deviations all` | | 125 / 2 / 11 / 7 (items 88, 109, 120 kept; the bodies after them the file's again where a later fallback brought them) |
| default, mitcad#389 | 122 / 2 / 14 / 7 | 124 / 1 / 13 / 7 (Plane1 and Revolve4 parametric; Sketch14's 4 linked curves projections, the design's linked curves as projections 84 → 96 of 197) |
| default, mitcad#396 | 124 / 1 / 13 / 7 | 125 / 0 / 13 / 7 (Sketch14 parametric; final bodies 6 / 6 the file's, modelling inputs 69 read / 14 inferred, unchanged) |

## A sketch solved within the geometric tolerance (mitcad#396)

`db73863f`'s Sketch14 (item 140) left out the coincidence of a profile's
corner with a linked spline: solved with it, the corner moved 1.3 µm,
beyond the sketch's tolerance of 1e-4 mm. Traced:

- **The file's spline is an approximation.** Its two linked splines are
  the thread root's helices (radius 20.66495 mm, 5 turns) projected onto
  the plane through the thread's axis; the file stores each as 50 cubic
  pieces (151 control points, interior knots of multiplicity 3) whose
  extremes reach 20.6563 mm instead of the radius: up to 8.1 µm off the
  exact curve. The file's corner lies on the exact curve: 7.2 µm off the
  stored spline (what mitcad#389's first look saw as "kept only within
  7.2 µm").
- **The replay's curve is exact.** The replay's six root edges keep their
  radius within 1.3e-6 mm, the chain joins them exactly
  (`join_curves`), and the file's corner lies 4e-8 mm off the joined
  projection. Neither the knots nor the join moved it.
- **The solver's start moved it.** A point on a spline is solved with the
  spline's parameter as an unknown, started at the best of a uniform
  sampling (32 samples per control point; on the joined spline of 105
  control points over 5 turns, a step of about 0.1 mm along the curve).
  The solve shared the gap between the parameter and the point, and the
  corner slid 1.3 µm along the curve. The start is now refined between the
  samples next to the best one (golden section, `mitcad-solver`
  `System::spline_param`): the corner stays within 1e-7 mm, and the
  sketch comes in parametric with every constraint.

The sketch's acceptance follows the import's geometric tolerance
(mitcad#224) too: a solve that moves the file's points by more than
1e-4 mm but within the tolerance (0.01 mm by default, `--geometric-tolerance`)
is the file's sketch where the regions the solved sketch bounds are the
file's (`linked::regions_kept`, the regions with the solved positions
against those with the file's, the points held on a curve put on it);
its note says how far the points moved ("solved within the geometric
tolerance: points up to … mm from the file's"), and the item's
`geometric_deviation` records it above 1e-3 mm. A corner 7 µm off a
stored approximate spline keeps its coincidence that way; a solve that
would split a region (a line 2 µm short of an edge, lengthened across it
by its dimension) keeps the file's positions with the constraint left
out or the dimension driven, as before. Tests:
`a_point_on_a_long_spline_stays_put` (solver),
`a_solve_within_the_tolerance_that_changes_the_regions_drives_the_dimension`.


## A drum of a 2026 writer, item by item (mitcad#719)

A drum of six components (68 items, design `3282222f`) written by a
2026 writer (2706) came in with 17 of its items parametric: 37 fell back,
among them every hole ("no diameter") and the first extrusion of every
component ("no bodies to extrude through"). The causes, in the order they
showed:

- **Parameters of class version 10.** None of the design's 263
  parameters decoded: the flags after the expression take 11 bytes in
  class version 10 (10 in versions 8 and 9), the user flag still the
  last, and the `u32` before the comment is 5. Without parameters no
  feature had its sizes (`decode::parse_parameter`).
- **A tail that lists its own item.** A hole whose sub-items are the hole
  itself ends its tail with `u32 1 | ref self | 00 00 00 | ref health`;
  read 20 bytes later the zeros look like a tail with an empty base name,
  the index 256 and no sub-items, so three holes lost their result
  numbers and their states. The `u32` after the index is zero on every
  item; a candidate with another value is no tail. The same false match
  took the tails of derived contexts and of cut-paste items in other
  designs (their names, result numbers and sub-items decode now).
- **A tapped hole's modelled thread is its last operation.** The thread
  sub-item has a result number of its own, the hole's plus one, whose
  state cuts the thread into the bore (`_f3d.last_result_no`, modelled
  threads only). The hole with its thread is checked against that state;
  before, it was checked against the bore alone (14 % off) and the next
  hole took the thread's state.
- **Patterns of tapped holes repeat their threads.** A thread leaves no
  tool, so a pattern of the holes copied bores without threads (6 % less
  volume removed). Threads are repeated as fillets and chamfers are, on
  the copies of their faces (`dressup_copies.rs`; a mirror's image turns
  the other way), and the import lists a tapped hole's thread with the
  hole in a pattern's features.
- **Circular patterns about an arc edge.** MitCad's axis of a circular
  edge (and an origin axis) points the way of its largest coordinate; the
  file turns about its stored axis line, here (0, -1, 0). The angle is
  negated where they disagree (`Importer::circular_angle`), so the copies
  go the file's way round instead of off the segment. A rectangular
  pattern along an edge or an axis of its own negates its distance alike.
- **A pattern of faces whose selection lost a neighbour.** The faces of
  two cut-outs were selected before a corner of the sketch was rounded:
  two walls the recipes name as neighbours have the rounding between them
  now. The selection with the face that meets both (and no other
  selected face) is tried first, as the file's result has it on every
  copy, then the selection as it is (`ops::bridging_faces`; its inputs
  count as inferred). The tool of faces of separate cut-outs is a
  solid of each (`geometry::face_tool`; it was one shell, not connected).
- **Holes at distances.** A hole whose position definition gives two
  edges of its face and the distances comes in at those distances
  (`face_offsets`) first: the point the file keeps with it lay 3.2 mm off
  (the volume the same, so the history took it, and the bodies after it
  were 3.2 mm off). Holes on a shaft's side are measured from the
  shaft's end face (the one slot of role 33 holds that face): the new
  placement `cylinder_offset` (the distance along the plane's normal,
  along the axis for an end square to it), where the kept point lay
  296 mm off. Points on a cylindrical face go across its axis.
- **Cost.** A hole's history guesses come after its decoded definitions
  are tried (with the history and a decoded position; else there are
  none after the first part), and bodies the file's operation left alone
  are not compared for removed material: on the shaft with modelled
  threads that boolean took 13 minutes and more than 6 GB at a hole of
  another component.
- **An item's own operations before its last.** A rectangular pattern of
  holes makes its copies in operations before its last one, which changes
  nothing; it is no item that failed in the file. The operations no item
  names count as the next item's only after an earlier item named one of
  the blob's (the blob's start is no item's).

Now 58 of the 68 items are parametric and one falls back; the others are
the placing of occurrences and one pattern skipped with it. What is left:

- **Tapered pipe threads.** Two holes on the shaft are tapped `1/2 - 14
  NPT` (cosmetic): the file's thread sizes each bore to its taper in two
  operations of its own (75 mm³ a hole), which MitCad has no thread for.
  The holes come in, but the state after them is brought by a base
  feature; the rectangular pattern of the holes is 1.1 % off and skipped,
  and the circular pattern of both falls back.
- **The start of a tapped hole's modelled thread.** MitCad's thread on a
  hole's wall starts at angle 0 (the walls do not exist before the hole);
  the file's starts elsewhere, 0.42 mm apart, and the pattern's copies
  take the angle about their own axes. The bodies match the file's in
  volume (1e-7) but not within the geometric tolerance.
- **A row of dimples 0.4 mm off.** The segment's rectangular pattern of
  dimples matches its state within 2.4e-4, its body 0.4 mm off the file's
  after it (cause not traced yet).

### The follow-ups (mitcad#733)

Now 60 of the 68 items are parametric, none falls back, and no base
feature stands before a pattern; five of the six final bodies lie on the
file's within the geometric tolerance (the shaft within 1e-4 mm, the
others exactly), from three:

- **Taper pipe threads.** The thread objects of the two `1/2 - 14 NPT`
  holes and of the lid's `Rc 1/2` hole (type `ISO Taper Internal`) store
  the angle 0, the tap drill as both diameters and the pitch diameter 0,
  so the decoder took them for no thread; after the handedness byte come
  five numbers, all 0 on straight threads: the taper's full angle (2
  atan(1/32)), the height h, the tap drill, the length and the pitch
  diameter at the small end. The lid's hole lists no sub-items: its
  thread is the thread object that names it as its hole. The file's
  thread sizes the bore to the tap drill (0.18 mm³) and cuts its taper
  (150 mm³), a cone of 1:16 on the diameter whose minor diameter at the
  hole's start is the small end's pitch diameter grown over the length,
  less h (NPT: E1 − 0.8 P, within 1e-4 mm of ASME B1.20.1; the `Rc 1/2`
  hole's 0.22 mm below ISO 7-1's gauge diameter less 2 h, so the import
  takes the file's numbers as the thread's `diameters`). MitCad has taper
  pipe threads now (`npt`, `iso_taper` with `taper`, which the import sets;
  threads saved before stay straight), cosmetic ones tapering the bore,
  and the thread's operations end the hole's state, as a modelled one's
  do.
- **A pattern whose copies have no taper.** The shaft's rectangular
  pattern of the two tapped holes keeps its copies as plain bores (sized,
  not tapered), while the circular pattern of the holes and that pattern
  tapers its copies of the holes. The pattern's objects are tried with
  the holes' threads, then (inferred) without them.
- **The angle of a tapped hole's modelled thread.** It is measured in the
  thread's state as a thread item's (the hole is made on its own first to
  read its walls): the two M10 threads stand at 60 degrees. A pattern's
  copy of a modelled thread is the original moved there: its angle is
  where the moved helix lies on the copy's face, not the original's angle
  about the copy's own axis (`thread::copied_angle`).
- **The segment's dimples, left.** The first deviation is the segment's
  rectangular pattern (item 51) of the dimple, its drill dent and their
  circular pattern (8 rows over SegmentAngle × 7/8 = 26.25 degrees,
  identical compute): the file's state after it has the original column
  at the circular pattern's steps of 3.75 degrees, but every copied
  column at steps of 3.757143 degrees, 26.3/7 (the dimples' counterbore
  axes in the stored body: 166.875, 170.63214, 174.38929 … degrees). The
  copies lie up to 0.40 mm (the eighth row) off the replay's, which
  repeats the circular pattern's own transforms. 26.3 is the total angle
  rounded to a tenth of a degree, the angle's display precision; the
  file stores no 26.3 (neither the parameters nor the design stream).
  Repeating a nested pattern with a rounded angle is not done: it is a
  quirk of one file's history, so the body after the pattern stays 0.40
  mm off (its volume within 1e-5).

## Corners where a rounding ends after an edge overflow (ninth round of mitcad#236)

The designs whose roundings the census of 11.10.2026 left failing at a
vertex, imported again one by one with the dressup dump (18 designs by
content id), still fail at a rounding's end in five items; each failing
fillet was replayed from the dump with OCCT's fillet alone on the
replayed body before it (for item 23 of `f5e08b18` the history's stored
body lies within 5e-12 of it).

| Item | Kind at the end | Now |
|---|---|---|
| `f5e08b18` 23 (Fillet14, 0.5 along a step's foot) | the contact on the step leaves it into the bar's rounding, which ends the blend 0.5 past the vertex on its edge's line with the floor | parametric and verified (port patch 1140) |
| `f9d6d78a` 24 (Fillet4, 1 along a top outline) | the outline's corner arc runs past a wall rising from the top: the arc's piece lies wholly past the wall and is dropped, and the corner caps the next piece's prolongation with the wall, which it does not meet | falls back (`the rounding's end does not meet the face at the end`) |
| `99ef321f` 22 (Fillet32) | OnSame end on a bore's rounded rim: the contact does not reach the edge at the vertex | falls back, not traced further |
| `49ccc315`, `e41d24ac` 35 (Fillet9) | corners of two roundings and four sharp edges: two faces met round the vertex share no edge | falls back, not traced further |
| `b596234a`, `9c3751cd` 63 (Fillet10) | the corner joining two roundings: two faces met round the vertex share no edge | falls back, not traced further |

**`f5e08b18` item 23.** A block beside a bar reaches 0.073 mm further
out along the floor than the bar; the bar's floor edge is rounded with 3
and the block's with 8, so the block's face beside the bar is a step
between the two profiles that narrows to a point where the bar's rounding
comes tangent to the floor. The item rounds the step's foot with 0.5.
Near that point the step is lower than the ball: its contact leaves the
step across its edge with the bar's rounding (the edge overflow), and the
bar's rounding cuts the blend from there to the end; the cut's end, where
the floor contact meets the bar's rounding, lies on the line of the
floor's edge with the bar's rounding 0.5 past its end. OCCT's analytic
cut to the end looked for that point on the edge only; the corner then
looked for the floor's edge with the block's rounding to cross the bar's
rounding, which passes 0.9 µm above it, and failed. With port patch 1140
the end is taken on the edge's line continued (the two faces are tangent
along it), the bar's rounding grows up to the cut and the edge is
prolonged to the end, as the file has it: the result's faces lie on the
file's (the boolean differences with the stored body are empty both
ways), its change of volume is 0.04 % off the file's, and the bar's
rounding grows by the file's 0.41 mm². The same chain's other three ends,
built before by the corner, now come from the same cut (one of them, whose
cap the corner had cut along the wrong arc of the intersection, is right
only now).

**`f9d6d78a` item 24 (left).** It runs on the stored bodies of item 22's
fallback. The rounding of 1 along the top's outline ends at the vertex
where the outline's corner cylinder (radius 2) meets a wall rising from
the top at a sharp edge. The blend's contact on the top already lies on
the wall's foot at the start of the outline's straight edge, so the
analytic piece along the corner arc (a torus) has its top side wholly past
the wall; it is given up, and the corner caps the straight piece's
prolongation with the wall's plane, which that prolongation does not
meet. The file's result keeps the torus along the arc (0.49 mm²) and a
sliver of the cylinder (0.064 mm²), cut by the wall's plane grown by
0.23 mm². What it needs: the arc's piece cut by the wall (a cut to the end
whose face beyond is the wall, met by the top contact before the piece
starts).

The 18 designs, imported again with the patch, item by item against the
import before it: only `f5e08b18` item 23 changes (fallback to parametric:
26 of 28 items parametric, 2 skipped; the final bodies within 5e-6 of the
file's by volume as before); every other item of the 18 keeps its
outcome.

## A rounding round a corner cut by a wall across it; the corners left (tenth round of mitcad#236)

The items the ninth round left, each replayed from the dressup dump with
OCCT's fillet alone on the replayed body before it.

| Item | Kind at the end | Now |
|---|---|---|
| `f9d6d78a` 24 (Fillet4, 1 along a top outline) | the outline's corner arc runs past a wall standing on the top across the corner's rounding | parametric and verified (port patch 1170) |
| `99ef321f` 22 (Fillet32, 0.5) | the chain turns at a convex kink between two cylinders just before its last edge, 0.84 long, which ends where an earlier rounding of a bore's rim crosses the cylinder: no piece on that edge, and the OnSame corner finds no point of the contact on an arc ("no point on arc"). The file's result pivots the ball about the kink (a torus of radii 0.5 and 0.5) and ends against the rim's rounding | falls back |
| `49ccc315`, `e41d24ac` 35 (Fillet9, 2.5 round a rim of eight arcs) | at each of the eight vertices between the arcs a radial hole of radius 0.75 grazes the top face (its crest at the top's height): the walk round the vertex meets two faces with no common edge ("Failed to find edge") | falls back |
| `b596234a`, `9c3751cd` 63 (Fillet10, 3, concave) | two struts' cylinders of radius 19.5 meet a facet of 5.4 mm² at the joint, narrower than the radius; the corners of the two roundings at the facet's ends: two faces round the vertex with no common edge | falls back |

**`f9d6d78a` item 24.** It runs on the stored bodies of item 22's
fallback. A rounding of 1 along the top's outline, round the outline's
corner (rounded with 2) up to the vertex where a wall standing on the top
crosses the corner's rounding at a sharp vertical edge. The contact on the
top runs onto the wall's foot already on the straight edge before the
corner: the analytic piece round the corner lies wholly past the wall and
the straight piece's start is an extension with its top side given up.
The cut to the end (`ChFi3d_KPartCutToEnd`) took that extension for its
first piece and gave up; the corner capped the straight piece's
prolongation with the wall, which it does not meet. With port patch 1170
the given-up pieces make way for the cut ones, and the end past the vertex
(1140) needs only the wall and the corner's cylinder to go on meeting
along their edge's line: the wall grows down to the cut, 1 below the top,
as in the file. OCCT alone on the replayed body: the boolean differences
with the stored body are empty both ways, the change of volume 0.013 % off
the file's (the torus 0.4888 against the file's 0.4886 mm², the wall
grown by the file's 0.23 mm²).

The 18 designs of the ninth round, imported again with 1170 item by item
against the import before both rounds: `f5e08b18` item 23 (ninth round)
and `f9d6d78a` item 24 change, from fallback to parametric (`f9d6d78a`
69 of 78 items parametric, 5 fallbacks, 4 skipped; the bodies its items
build after it within 7e-8 of the file's by volume); every other item of
the 18 keeps its outcome.

## The corners left after the tenth round (eleventh round of mitcad#236)

The three items the tenth round left, replayed again from the dressup dump
with OCCT's fillet alone on the replayed body before each, and compared
with the stored body after it near the failing vertices. None is fixed:
each needs a corner construction of its own, larger than a guarded change
to an existing one.

- **`99ef321f` item 22 (Fillet32, 0.5 along a wall's outline).** A bore
  of radius 3 through the wall runs 0.02 mm into a round bar of radius 5
  standing on the wall (the axes 7.98 apart against the radii's 8), and
  the bore's rim on the wall is rounded with 0.3: the bar's top carries a
  sliver of the bore's surface and of that rim rounding about 0.84 wide.
  The chain's last edge, the wall's edge with the bar across that sliver,
  is its own stripe; at its end both of its contacts lie inside their
  faces (the bar's contact 0.5 off the wall passes beside the rim
  rounding, the wall's contact 0.43 outside it), so the OnSame corner
  finds no point on an arc ("Corner OnSame : no point on arc"). The
  file's result pivots the ball about the sliver's edge line (a torus of
  radii 0.5 and 0.5 about it) and trims the rim rounding slightly.
- **`49ccc315`, `e41d24ac` item 35 (Fillet9, 2.5 round a rim of eight
  arcs).** At each of the eight vertices between the arcs a vertical slot
  1.5 wide runs down through the wall, its top end rounded with 0.75 so
  that its crest touches the top face along a line at the rim: the top
  face and the slot's end cylinder meet only along that tangent line. The
  walk round each vertex meets two faces with no common edge ("Failed to
  find edge"). The rounding must run over the slot's mouth, opened by the
  rounding itself.
- **`b596234a`, `9c3751cd` item 63 (Fillet10, 3, concave).** At each of
  two nodes of a frame of tubes (outer radius 19.5) three struts meet a
  triangular facet of 5.4 mm², narrower than the radius; the item rounds
  the facet's three edges. The two roundings at each facet corner, with
  the struts' sharp edge between them, fail ("Failed to find edge"). The
  file's result replaces the facet by three blend faces between the
  struts (B-splines of about 239, 239 and 164 mm²) that run on along the
  struts' intersections: a node blend of three tubes, not a corner of
  two roundings.

## The pivot corner over the sliver of `99ef321f` item 22 (mitcad#1203)

The design's profile, extruded along x from the end face x = -7 to 7, has
a convex arc of radius 5 (the bar, axis at y 15.5, z 10) followed by a
concave arc of radius 3 (axis at y 16.7457, z 17.8808) that meets it not
tangentially but along the line L (y 16, z 14.975), with a turn of about
9 degrees: the concave arc runs 0.02 mm into the bar. The concave arc's
edges with the end faces are rounded with 0.3, which leaves a sliver of
the bar's surface next to the end face, 0.3 long along x and 0.84 wide,
between L's end and the vertex V where that rounding meets the bar. Item
22 rounds the end face's outline with 0.5; the chain's last edge is the
end face's edge with the bar across the sliver, up to V.

What the file's result does there (its stored body after the item):

- The rounding along the bar's end edge (a torus of radii 4.5 and 0.5)
  ends at the section through L.
- From there the ball pivots about L: its centre turns on a circle of
  radius 0.5 about L in the plane x = -6.5, from the bar's normal at L
  through about 84 degrees, touching the end face all along (a horn
  torus of radii 0.5 and 0.5 about L, 0.22 mm², its contact with the end
  face a circle of radius 0.5 about L's foot).
- That torus is cut by the concave cylinder, by the 0.3 rounding and by
  what is left of the sliver (0.027 mm² of the bar), and ends in a point
  on L at x = -6.5; the 0.3 rounding is trimmed by 0.0034 mm², and the
  chain's last edge and most of the sliver are gone.

OCCT's stripe for the last edge reached V with both contacts inside their
faces, and no existing end fitted: the walk stops at L's section, what
follows is an extension of no length, and the corner failed. Patch 1220
(`PerformPivotAboutCreaseAtEnd`, a construction of its own beside 0951's
`PerformPivotAtStepEnd`) builds the file's end: where the end piece's
contact on one face stops inside a line edge of it square to the plane at
the end, at a crease of less than 30 degrees, with the end's vertex past
that line (not its own end, where the faces beyond cut the end as
before), the stripe ends at that
line's section and a corner stripe of the horn torus about it closes the
end, cut by each face it meets on its way to the plane (a section of the
torus with the solid), against the plane along the circle about the
line's foot; at a first end the corner stripe runs the other way. On the
item's dump (both ends of the outline) the result is valid and its
boolean differences with the stored body are empty both ways; the new
faces match the file's (the horn torus 0.220835 against 0.220833 mm², the
sliver's remnant 0.027086 against 0.027066 mm²). In the import of the
design alone item 22 (Fillet32) is parametric and verified, change
difference 0, and so is item 23. Knock-on: the fallback at item 22 used
to bring the file's body, which hid the deviations of items 20 and 21
(Fillet30, change difference 0.107, and Fillet31, both verified within
0.01 mm): the final body now differs from the file's by -0.0021 % in
volume, with the same 150 faces. The items fixed in mitcad#236's rounds
(`f5e08b18` 23, `f9d6d78a` 24, `69ca6c23` 8) import as before, their
reports the same with and without the patch. OCCT-only test: a bar with
a concave arc meeting it with a small overlap, its rim rounded, the end
face's outline rounded, in `geometry/tests/test_fillet_corners.cpp` (no
result without the patch).
## The node blend of `b596234a`/`9c3751cd` item 63 (mitcad#1205)

Item 63 (Fillet10, 3) rounds the five valleys where the tubes of a frame
meet (outer radius 19.5, bores of 17.5, along four edges of tetrahedra
from one point, the frame cut by a side plane): at each of two nodes three
tubes meet, and a rod of radius 2.5 along the node's axis, capped square
to it just past the point where the three tubes' surfaces meet, leaves a
facet of 5.4 mm² between them. The valleys run from the facets' vertices
to the side plane, one from node to node. With the edges found by their
names in the file OCCT fails at the nodes ("the rounding along edge … and
the rounding of another edge intersect each other"; with the facet's
edges, as the ASM history state names them, "Failed to find edge").

What the file's result is: each valley's rounding is the ball of 3
rolling between the two tubes (its contacts on them are plane sections,
ellipses, as for two tubes of one radius whose axes cross), run on past
the facet through the node, and the three roundings at a node keep what
lies outside each other: they meet along their crossings and at one point
of the node's axis, and the facet is buried. The point is where the
rounding's pipe about its ball's centre (an ellipse at 22.5 from both
axes) crosses the axis, 35.2017 from the tubes' crossing along it; the
file's vertex lies at 35.202. No sphere closes the node (a rolling-ball
corner would put one about the point 22.5 from all three axes, 3.77 off
the file's vertex): the ball's centre for the meeting point lies past
where the ball touches the third tube.

`geometry/src/node_dressup.cpp` builds that, MitCad-side, as
`mitred_dressup` does for its corners: where OCCT's fillet fails, a set
of concave edges between convex cylinders of one radius whose axes cross,
each valley ending on a plane or at a vertex of a facet all of whose
vertices end valleys of the set, is rounded valley by valley. Each
valley's rounding is OCCT's own, of the valley edge of the two tubes alone
(as solid rods, cut by the end's plane at a far end and, past a node,
square to the valley three radii beyond the facet's vertex), less the
rods; at a
node it keeps out of the node's other tubes (within a ball about the
facet's vertex: inside a tube it adds nothing, and past the node its bore
may lie there). The roundings are joined to the body together; the
union does the cutting at the nodes. A valley the booleans split into
edges between the same two faces is one rounding.

On item 63's dump the result is valid, with the file's 34 faces, and its
faces lie on the file's (its roundings' areas within 0.01 mm² of the
file's 239.19, 239.18 and 163.65 mm²); its volume is 0.007 mm³ off the
file's. In the imports of the two designs alone item 63 is parametric and
verified, and so are items 64 and 65 after it (item 65 fell back before).
Knock-on: the final body now differs from the file's, 42 faces against 39
and -0.0003 % in volume: item 64 (Fillet14, two edges of radius 1 at the
side plate's hole) splits faces otherwise than the file, as it did on the
file's own body when item 63 fell back (40 faces against 36 then), which
the fallback at item 65 used to hide. Geometry test:
`geometry/tests/test_fillet_tube_node.cpp`, the frame of the design with
two nodes (its roundings on their pipes within 1.2e-6 mm, meeting on the
nodes' axes within 1.6e-6 mm of the computed point; the fillet fails
without the construction).

## The rods' feet of `b596234a`/`9c3751cd` item 64 (mitcad#1207)

After item 63 builds (mitcad#1205), item 64 (Fillet14, 1) is parametric
and verified, change difference 0, but its result has 39 faces against
the file's 36 (and the final body 42 against 39). The item rounds the
feet of the two rods along the nodes' axes (radius 2.5, mirror images in
z = 0) where they stand on the side plate's inner plane; the two feet
meet at two vertices in z = 0, where the rods' own edge between them
(left sharp) ends. Near the first vertex the plate's hole (radius 7.5)
passes 0.83 from it, inside the rounding's radius: both roundings run
over onto the hole's wall there.

The file's result: each foot rounding one face (16.6899 mm²), its contact
leaving the plane onto the hole's wall at z = ±1.055, the two meeting in
a crease in z = 0 from the hole's wall to the rods' edge (a mitre of
mirror images); the hole's faces whole (141.3717 and 141.3916 mm²).

What MitCad builds: OCCT's fillet fails at the first vertex ("BRep_Tool::
no parameters on surface", ChFi3d_IsInFront: the two stripes' common face
there is the hole's cylinder, which does not hold the corner's vertex).
Each stripe has three pieces on three surfaces: one with its contact on
the plane, then two rolling on the hole's rim edge (OCCT's edge overflow,
the ball touching the rim's line) down to z = 0, where it ends at the
rim's vertex, its contact on the rod at z = ±0.035, not on the rods'
edge: PerformTwoCorner finds no pivot there. The file's rounding instead
touches the hole's wall past the rim (its contact there a curve on the
wall, 0.016 below the rim at z = 0), one face with its part on the plane.
The cut-out route of mitcad#311 builds it instead (the holes cleared, the
rounding built on the plane, the holes cut out again): each foot rounding
comes out as two faces on two surfaces of OCCT's corner on the cleared
plane (16.504 and 0.197 mm², together 0.0107 mm² more than the file's
face), and one hole's face in two (136.698 and 4.674 mm², together the
file's 141.372) along that corner's edge in z = 0. So 3 faces more: the
pieces of a different corner, not a split of the file's faces; within
the import's check of 0.01 mm.

Tried, none giving the file's faces: OCCT's corner with the vertex's
parameters on the hole taken from the nearest point (port patch 0143's
mode for chamfers) gives an invalid result (the corner falls through to
the plate filling: no pivot) and changes the input's geometry; each foot
alone fails at the other rod ("OneCorner : bouchon non ecrit"); a foot on
the body cut at z = 0 fails in the data structure's rebuild
(TopOpeBRepDS_DataStructure::Point); joining the pieces the cut-out
route leaves (one surface on both sides of an edge the put-back made) does
not apply, the pieces lying on different surfaces. A corner construction of its own in the port, beside
PerformTwoRolledCorner (two stripes on a common face
(here the hole's wall, not holding the vertex) whose other contacts lie
on two faces meeting along an edge through the vertex (the rods' edge),
each prolonged to and cut by the crease where their surfaces cross, from
the common face to that edge, both ending on it), would build the corner,
but not the file's faces: OCCT's three pieces of each rounding stay three
faces (40 against 36, where the cut-out route gives 39). One face per foot
needs the walk to take the hole's wall rather than its rim past the plane
and one surface over the plane and the wall, which OCCT's fillet does not
make (a face per piece of the stripe on its own surface).
## A rounding over slot mouths whose tops touch the top face (mitcad#1204)

`49ccc315`, `e41d24ac` item 35 (Fillet9, 2.5 round a rim of eight arcs),
traced on the body before the item from the dressup dump (it is the
history's stored state: the item before falls back). Fixed by the OCCT
port's patch 1210 (`third_party/vcpkg-ports/docs/fillet-corners.md`): item
35 of both designs is parametric and verified.

**The configuration.** The rim is a circle of radius 93.5 at the top
(z = 307.4635) split into eight arcs, the edges between the top plane and
eight pieces of the outer cylinder. Each piece is only 2.17 high: below it
an earlier rounding of radius 5 (a torus about the axis, stored as
B-splines) turns the wall outwards, so the ball of 2.5 overflows the
cylinder onto that rounding. At each of the eight vertices a fin 1.5
thick (two planes 0.75 off a radial plane) stands out of the wall; its
top is a cylinder of radius 0.75 about a radial axis 0.75 below the top,
so that its crest touches the top plane along a radial line with no edge
there. Four edges meet at each vertex: the two arcs and the two curves
where the fin's top cylinder cuts the two cylinder pieces. The top plane
and the fin's cylinder have no common edge.

**OCCT.** The eight arcs are tangent, but each vertex has four edges, so
the spine stops there: eight stripes, each ending at two vertices, with
two roundings and the fin's edges at every vertex. The corner's walk
round the vertex looks for the edge between the top plane and the face
beyond the stripe's side (`ChFi3d_Builder_0.cxx`, "Failed to find edge"):
there is none, the faces touching only along the crest line. All eight
vertices fail; with one arc's edge alone its two vertices fail the same
way.

**The file's result** (the stored body after the item, volume 820.97 mm³
less, 326471.995 → 325651.020 mm³). Each arc's blend (the ball between
the top plane and the radius-5 rounding; the 2.17-mm cylinder piece is
consumed) runs on past the vertex over the fin's top and is cut there by
the fin: along its lower part by the fin's side plane (from
(93.45, 0.75, 304.63) to (92.76, 0.75, 306.71) at the +x fin), along its
upper part by the fin's top cylinder, up to the crest's point on the top
plane, (90.978, 0, 307.4635), where the two arcs' blends meet. The fin's
top cylinder grows inwards along its own surface to the blends (3.53 →
7.16 mm²), and the top plane ends at that point.

**The fix.** No corner builder of ChFi3d (`PerformOneCorner` OnSame and
OnDiff, `PerformIntersectionAtEnd`, the cut to the end of 1140 and 1170,
`PerformMoreThreeCorner`) intersects a blend with faces away from the
vertex's own, so patch 1210 adds a construction of its own, tried by
`BRepFilletAPI_MakeFillet::Build` only where the fillet failed at faulty
vertices that are all such mouths: the body less a slab through each
mouth is rounded (the blends then end plainly at the slabs' walls), each
blend's surface is prolonged across its slab, and the slabs' part of the
body is put back less what lies past the prolonged blends, keeping the
fins' tops, so that the fins' cylinders and walls grow up to the blends.
On item 35's body: valid, 304 faces, the faces of each body on the other's
within 2 µm (OCCT's walked blend against the file's along the arcs), the
boolean differences empty both ways with a fuzzy value of 2 µm. The tests
are `geometry.port.1210` and `geometry.port.5660` on synthetic lips; the case
is `fillet-slot-mouths` of `MITCAD_GEOMETRY_CASES`.

**After it.** Item 36 (Fillet10) of both designs is now tried on the
built item 35; it failed (mitcad#1215, below) and is fixed by patch 1230.

**Tried first.** Removing the eight fins (`BRepAlgoAPI_Defeaturing` of the
faces of each), rounding the healed rim and putting the fins back: the
healed body came out invalid and smaller, so the rounding found no edges
to take. A synthetic ring with fins whose crests touch the top (OCCT
booleans of a ring, boxes and cylinders) comes out invalid at the tangent
line, so the test reads the case's body; with the crests 0.1 below the
top the rim's rounding builds (no vertex on the rim).

## The inner rim rounded over the top of `49ccc315`/`e41d24ac` item 36 (mitcad#1215)

Item 36 (Fillet10, 2.5) rounds the inner rim of the ring whose outer rim
item 35 rounded (above), traced on item 35's built body from the dressup
dump with OCCT's fillet alone. Fixed by the OCCT port's patch 1230
(`third_party/vcpkg-ports/docs/fillet-rolling-ball.md`): item 36 of both
designs is parametric and verified, items 35 and the others as before.

**The configuration.** The ring's top is 5 wide between the inner cylinder
(radius 88.5) and the outer rim (93.5). Item 35's blend of 2.5, which
overflowed from the outer cylinder onto the rounding below it, meets the
top at radius 90.978: the top left is 2.478 wide. The inner rim is a closed
chain of 17 circular edges between the top and the inner cylinder (the
cylinder is split at the eight mouths and at its seam). A ball of 2.5
rounding it would touch the top at radius 91.0, 0.022 past the top's far
edge, where item 35's blend begins tangentially; that blend curves away
from the ball exactly as fast as the ball's own sphere (both radius 2.5),
so the ball touches it along a whole section. OCCT's walk overflowed onto
it and failed at once ("the walk between the two faces fails").

**The file's result.** The inner blend is a torus of radius 2.5 about the
axis passing through the top's far edge all round (its distance to the
torus centre circle 2.5000 to 2.5006 in the file's B-spline), meeting item
35's blend there; the top face is gone.

**The fix.** The ball rolls on the top's far edges (OCCT's surface/edge
blend) instead of overflowing onto a face curving away as fast as itself.
Along the far boundary of the top the crests at the mouths leave sliver
edges of 2 to 7 µm between the top and a fin's cylinder in item 35's
result (at 90° and 270° in `49ccc315`, at 0° and 45° in `e41d24ac`); the
ball turns about the end of the edge it rolled on until it touches the edge
after the sliver (or rolls on from that edge's start where it reaches it
already), the piece of the ball between running along the sliver. At 270°
the inner cylinder's seam lies under a crest: the cylinder contact changes
face there. On both bodies the result is valid, its faces and the file's
round the rim on each other within 2 µm. The test is
`geometry.fillet_roll_over_blend` on the cases `fillet-roll-over-blend` and
`fillet-roll-over-blend-2` of `MITCAD_GEOMETRY_CASES`.

## A pin's foot rounded where a plate's end goes on from it, again (mitcad#1336)

`5ef2dbd5` imported at 88 / 3 / 7 (parametric / fallback / skipped of 98
items) on dev 49c6482c3, where main 641b06c1 (round 20 of mitcad#343) had
90 / 1 / 7: items 51 (Fillet5, the pin's foot of round 12) and 87
(Fillet27, the fin's top of rounds 18 and 20) fell back. Traced on this
design alone with the dressup dump, OCCT's fillet alone on the replay's
body and on the history's stored body before the item (OCCT built from
the port at each patch for TKFillet), and both builds' imports.

- **Item 51, two causes, each enough.**
  - **OCCT: port patch 1140 (with 1170).** On the stored body (the pin and
    the plate's rounded end one face, closed round the axis) OCCT's fillet
    alone is valid with the port up to 1120 (one torus, the material added
    4.76572 against the file's 4.76602 mm³) and not valid from 1140 on (an
    unorientable cylinder, a second torus with a negative area).
    `ChFi3d_KPartCutToEnd` took both ends past the vertex (1140's end along
    a tangent edge), where 0911's corner had cut them: the other contact's
    line is a closed circle, the analytic piece's parameters at its ends
    the whole line's a period apart, the last end's section found at the
    line's start, and at one end the side's edge with the pin was prolonged
    over the pin's seam. Port patch 1290 leaves such ends (the other
    contact's face closed round its surface) to the corner, as before 1140.
  - **The join of faces on one surface (mitcad#1261).** The replay's body
    after item 50 (Extrude7, the pin joined onto the plate) kept the pin's
    side (56.55 mm²) and the plate's rounded end (13.75 mm²) apart, where
    641b06c1 made them one face (70.30 mm², as the file). The pin is
    extruded from two regions; the extrusion's join (`joined` in
    `extrude.cpp`) makes its side one face closed round the axis, its seam
    where the regions met: along the plate's side's edge with its end.
    OCCT's merge after the join leaves such a closed face apart from an
    open piece of its surface (it joins open pieces into a closed face),
    and the join of faces on one surface did too. Such a group is now
    joined again with every closed face cut in two first
    (`ShapeUpgrade_ShapeDivideClosed`, `join_same_surfaces`): the pin and
    the plate's end one face again, the body after item 50 the file's 42
    faces. On that body the dressup builds item 51 with 1290: parametric,
    verified, its edge read by its name in the file.
- **Item 87 followed item 51.** At 641b06c1 it was parametric through the
  retry on the file's exact state (state 57, the varsi body replaced; the
  fin's rounding fails on the replay's body, whose fin top item 86's
  chamfer leaves 0.06 mm³ off the file's, within the tolerance). With
  item 51's fallback, its base feature brought the varsi body to the file's
  state 33 as well, so the replay before item 87 matched state 57 within
  the tolerance: the retry kept the replay's body and failed on it. With
  item 51 parametric again, item 87 is parametric through the retry as at
  641b06c1 (matched, its main faces on the file's within 0.01 mm).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 51 Fillet5 | 1 / 1 parametric, verified, edge read by its name in the file (1290, the join) | |
| `5ef2dbd5` 87 Fillet27 | 1 / 1 parametric, verified, inputs read, on the file's exact state (as at 641b06c1) | the rounding fails on the replay's body (item 86's chamfer 0.06 mm³ off): not built on the replay since round 20 |
| `5ef2dbd5` 30 Fillet4 | 0 / 1, as before | the file kernel's own corner (round 19) |

The design imported alone (release build, its reference folder): 90 / 1 /
7 of 98, history states matched 64 of 67 (as round 19), final bodies as
before (9.7e-6). `f3d.corpus_designs` names it (items 51 and 87
parametric, 87 allowed the retry on the exact state, a new seventh field;
30 falling back). Tests: `geometry.fillet_tangent_end_face` (a pin on a
plate's end, its seam along a side, failing without 1290) and the
boolean part of `geometry.suite` on the case `pin-plate-end-join` of
`MITCAD_GEOMETRY_CASES` (the body after item 50 as the boolean left it:
the pin and the plate's end one face, failing without the cut; no
synthetic layout reproduced the merge's refusal: a pin made with its seam
there, by a primitive or by a face of the plate's own cylinder, was joined
without it).

## A fin's top rounded on the replay's body after its chamfer (mitcad#1341)

`5ef2dbd5` item 87 (Fillet27, radius 0.2 on the fin's top edges) was
parametric only through the retry on the file's exact state (state 57):
on the replay's body the rounding failed. Traced with the dressup dump,
item by item on the replay's bodies and the history's stored ones, and
OCCT's chamfer and fillet alone (OCCT built from the port at each patch).

- **Not a deviation of the replay before the item.** Item 86's chamfer
  (Chamfer2) on the replay's body lies on state 57 within 3 µm (its cones
  end at the arcs' meridian sections, the file's a few micrometres short of
  them on the side strip). Run on the file's stored state 56 itself, the
  same chamfer gives the same body, and the rounding failed on it the same
  way: the operation, not the replay's state before it.
- **Three causes in OCCT, each hidden behind the one before** (port
  patches 1300 to 1302, `third_party/vcpkg-ports/docs/fillet-replay-1300-1302.md`):
  - Where an arc's torus ends, the rounding's contact on the top lies on the
    crease between the arc's cylinder and the spline's extrusion, convex by
    1.4 degrees. 0980's turn about a concave crease took it for concave
    (`ChFi3d::DefineConnectType` judged it 0.17 mm into the extrusion,
    where the spline has turned past the crease); the ball rolled on the
    crease's edge, which it leaves at once, and the walk failed on both
    sides (1300).
  - Coming to an arc's torus, the walk's contact on the chamfer reached the
    torus's start 2.2 µm along the spine before the guide's end; a step of
    2.2 µm made a piece the result's build could not join, the arc's edge
    left on one face (1301).
  - Three of the chamfer's faces (the parts that 0531 cuts it into over the
    narrow side strips) had no name: OCCT's history did not give them their
    edges, so the file's edge along the arc on one side was not found by its
    name (1302).
- **Item 89 (Fillet29, radius 1 round the fin's end) now builds on the
  file's exact state.** Before, it ran on item 87's result on state 57 (the
  retry had brought the fin's body to it); on the replay's chain both its
  sides' roundings are taken for overlapping where they reach the fin top's
  rounding (OCCT's walk then fails), and on state 59 it builds. Run on state
  58 with the replay's item 88 it builds too, so the first deviation is item
  87's own result at the fin's end: its corner faces there lie up to
  0.013 mm off the file's (a torus of 1.24 mm² in the file), within the
  import's check of item 87's corner faces. Not fixed here.
- **Item 85 (Chamfer1, the root's chamfer of 1.6 at 40 degrees between the
  fin's sides and the base's tori) is a walked B-spline** where the file
  has cones: OCCT has no analytic chamfer between a plane square to a
  torus's axis and the torus. The walked faces lie on the file's within
  1 µm and the items after it build on them; an analytic piece for it (a
  cone, built and checked within 5e-5 mm of the file's) made item 85 the
  file's, but the walked intersection of its end with the fin's spline
  extrusion, whose profile is only C0 at a knot, then got a curve 1.4 mm
  off on the extrusion and item 87's end at the base a broken edge: left
  for a follow-up with item 89.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 87 Fillet27 | 1 / 1 parametric, verified, edges read by their names in the file, on the replay's body (1300 to 1302) | |
| `5ef2dbd5` 88 Fillet28 | 1 / 1 parametric, verified, on the replay's body | |
| `5ef2dbd5` 89 Fillet29 | 1 / 1 parametric, verified, on the file's exact state (state 59) | the fin top's rounding's corners at the fin's end, up to 0.013 mm off the file's |
| `5ef2dbd5` 30 Fillet4 | 0 / 1, as before | the file kernel's own corner (round 19) |

The design imported alone (release build, its reference folder): 90 / 1 /
7 of 98 as before; `f3d.corpus_designs` names #89 (no longer #87) among the
items allowed the retry on the exact state. Test:
`geometry.fillet_fin_top_creases` on the case `fin-top-chamfer-rounding` of
`MITCAD_GEOMETRY_CASES` (the stored body before the chamfer and that body
chamfered by the import): every chamfer face generated by a contour edge,
the rounding built and closed, the stored body after it on the result
within 0.01 mm (each patch's part fails without it).

## A fin's end rounded on the replay's body (mitcad#1345)

After mitcad#1341, `5ef2dbd5` item 89 (Fillet29, radius 1 along the fin's
end face's edges with the root's chamfer and rounding, up each side to the
top) built only through the retry on the file's exact state (state 59).
Traced on the replay's bodies and the history's stored ones, with OCCT's
fillet alone (OCCT built from the port at each patch).

- **Item 87's end at the fin's end face (the first deviation).** The fin's
  last arc meets the end face, an extrusion of a spline stretch of the
  profile that goes on from the arc tangentially and falls away from it.
  The file's torus along the arc (1.24 mm² on each side) runs on past the
  vertex where the arc's edge ends, cut by the end face up to where it
  meets the chamfer's edge with the end face, 1.2 mm past the vertex. OCCT
  ended one side's torus at the vertex with a corner face (0.005 mm²) and
  left the chamfer's cone to meet the end face directly: 0.013 mm off the
  file's; the other side, walked, matched within 3e-4 mm. Run on the file's
  own state 57, OCCT gave the same end, so the operation, not the replay
  before it, was the cause. Port patch 1310
  (`third_party/vcpkg-ports/docs/fillet-replay-1310-1311.md`): the analytic
  blend runs on past the end, cut by the end face. Item 87's faces about
  the fin's end now lie on state 58 within 2e-5 mm.
- **Item 89 on the replay (the cause of its retry).** Each side's chain
  ends at the top at an OnSame vertex, and 0600's walk on past it with the
  end face's surface unbounded runs the contact on the end face over the
  top, past the top's crease. The replay's end face is the extrusion of
  the profile's spline stretch alone (a B-spline curve of four knots), the
  file's state the extrusion of the whole spline (thirteen knots, running
  on past the stretch's ends): the walk fell off the stretch's end at once
  and the two sides' roundings were taken for intersecting. That is why
  item 89 built on state 58 with the replay's item 88, as mitcad#1341 found,
  and also, with 1310 in, still failed on the replay. Port patch 1311: the
  extruded face's curve run on past the stretch's end by four radii
  (curvature continuous, within 1e-4 mm of the file's spline over the first
  1.6 mm). On the replay's body item 89 builds, and the stored state 60
  lies on it within 0.0006 mm round the fin's end.
- **Item 91 (Fillet20, radius 0.3 round the outlines of the plate's two
  sides) now needs the retry on the file's exact state (state 61).** It ran
  on the file's state before, because item 89's retry had brought the body
  to it; on the replay's body it gives an invalid result (crossing wires),
  with or without 1310 and 1311. Its walk along the plate's side where an
  earlier rounding of the plate's top edge meets it ends where that
  rounding vanishes into the side: on the replay that rounding ends in a
  point at the side's vertex and the walk ends in a point there, while the
  file's ends 0.04 short of it; the faces there lie within 2 µm of the
  file's. Left for a follow-up.
- **Item 87 at the creases between the top's arcs and spline stretches**
  (not the fin's end): the import's check passes it with seven of its new
  faces up to 0.012 mm off the file's, the walked faces next to the creases
  (their contact lines on the top lie some 0.07 mm from the file's, the
  faces tangent to the top there). Nothing after it depends on those faces;
  not changed here.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 87 Fillet27 | 1 / 1 parametric, verified, edges read by their names, on the replay's body; its end at the fin's end face the file's (1310) | |
| `5ef2dbd5` 88 Fillet28 | 1 / 1 parametric, verified, on the replay's body | |
| `5ef2dbd5` 89 Fillet29 | 1 / 1 parametric, verified, edges read by their names, on the replay's body (1311) | |
| `5ef2dbd5` 90 Fillet25 | 1 / 1 parametric, verified, inputs inferred as before, now on the replay's body (seven of the file's new corner faces, 0.8 % of their area, up to 0.044 mm off) | |
| `5ef2dbd5` 91 Fillet20 | 1 / 1 parametric, verified, on the file's exact state (state 61) | the walk along the plate's side ending in a point where an earlier rounding vanishes into it; was on the file's state through item 89's retry |
| `5ef2dbd5` 30 Fillet4 | 0 / 1, as before | the file kernel's own corner (round 19) |

The design imported alone (release build, its reference folder): 90 / 1 /
7 of 98 as before; `f3d.corpus_designs` names #91 (no longer #89) among the
items allowed the retry on the exact state. Test: `geometry.fillet_fin_end`
on the cases `fin-top-chamfer-rounding` and `fin-end-rounding` of
`MITCAD_GEOMETRY_CASES` (each patch's part fails without it).

## A plate's sides rounded on the replay's body (mitcad#1346)

After mitcad#1345, `5ef2dbd5` item 91 (Fillet20, radius 0.3 round the
outlines of the plate's two sides, x = -7 and x = 7) built only through the
retry on the file's exact state (state 61). Traced with OCCT's fillet alone
on the replay's body and the stored states.

- **The first deviation: the walk's vanishing end got a wrong parameter.**
  Each side's chain runs along an earlier rounding of the plate's top edge
  that comes tangent to the side at a vertex, (±7, 0.513, 45.99), and
  vanishes into it. On the replay that rounding is exactly tangent to the
  side there, and the walk reaches the vertex with no width left, stopping
  on the side's edge; the walk then set the other contact's end with the
  overload meant for a point on a restriction, which took that contact's V
  on the earlier rounding (-0.034, and 15.42 on the other side) for its
  parameter on the guide (36.96 and 0). The contact's end was then looked
  for at that parameter, far outside its curve, and the end's degenerated
  edge was made across the blend: the blend's wire crossed itself and the
  earlier rounding's was left open, on both sides. The faces there lie
  within 2 µm of the file's; the file's state 61 misses tangency at the
  vertex by 0.4 degrees and 2.6 µm, so its walk stopped 0.04 short with a
  section 0.0095 wide and `ChFi3d_ShrinkVanishingEnd` bent the blend's end
  to the vertex: the same operation built there.
  Port patch 1320 (`third_party/vcpkg-ports/docs/fillet-replay-1320.md`):
  that end keeps the walk's parameter. On the replay's body item 91 builds,
  valid, and its faces about the two vanishing ends lie on state 62 within
  0.0063 mm both ways; the import's check finds its new faces and the
  file's on each other within 0.01 mm.
- **Item 92 (Fillet21, radius 0.3), exposed.** It ran on the file's state
  while item 91 was retried there; now it runs on the replay's body. On
  the file's state 62 its result lies on state 63 within 0.0034 mm; on the
  replay's body it lies within 0.01 mm but at the corners where it meets
  item 88's roundings beside the plate's face at y = 11.75 (between
  z = 12 and 22 on both sides), up to 0.12 mm off state 63 there (the
  import's check: eight of its new faces, 1.4 % of their area, up to
  0.062 mm off; two of the file's up to 0.097 mm). The replay's body before
  it lies on state 62 within 1e-4 mm there but for that face, 0.0043 mm
  off (an earlier item's input beyond 0.001 mm). Its edges are now taken
  from the history (inferred).
- **Item 95 (Fillet24), exposed.** One of its edges, the file's edge at
  x = 7, y = 11.75 from z = 15.8 to 21 of item 92's corner there, is not in
  the replay: it builds only through the retry on the file's exact state
  (state 65).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 87 to 89 | 3 / 3 parametric, verified, edges read by their names, on the replay's body, as after mitcad#1345 | |
| `5ef2dbd5` 90 Fillet25 | 1 / 1 parametric, verified, inputs inferred as before, on the replay's body | |
| `5ef2dbd5` 91 Fillet20 | 1 / 1 parametric, verified, edges read by their names, on the replay's body (1320) | |
| `5ef2dbd5` 92 Fillet21 | 1 / 1 parametric, verified; edges inferred (read before, on the file's state) | its corners beside the face at y = 11.75 up to 0.12 mm off the file's on the replay's body; within 0.0034 mm on state 62 |
| `5ef2dbd5` 95 Fillet24 | 1 / 1 parametric, verified, on the file's exact state (state 65) | an edge of item 92's corner in the file, not in the replay |
| `5ef2dbd5` 30 Fillet4 | 0 / 1, as before | the file kernel's own corner (round 19) |

The design imported alone (release build, its reference folder): 90 / 1 /
7 of 98 as before; `f3d.corpus_designs` names #91 among the items
parametric, #92 among the inferred and #95 (no longer #91) among those
allowed the retry on the exact state. Test: `geometry.fillet_vanishing_side`
on the case `plate-side-vanishing-rounding` of `MITCAD_GEOMETRY_CASES`
(invalid, 0.36 mm off, without 1320).

## The inner rim rounded past the cylinder's seam (mitcad#1370)

After mitcad#1261, item 36 of `49ccc315` and `e41d24ac` (Fillet10, 2.5,
the inner rim of mitcad#1215 above) fell back again: the rounding along
the rim stopped part of the way, the walk between the two faces failing.

- **The cause: the faces on one surface joined after item 35.** mitcad#1261
  joins the faces of one surface after each feature, so item 36's input is
  no longer the body 1230 was made on: 208 faces against 304, the ring's
  top one face with 30 edges, the inner cylinder one face closed round its
  axis with its seam at -90 degrees under a fin's crest (where item 35
  leaves a sliver edge of 6.5 µm), the inner rim one closed edge. 1230's
  re-walk is reached: the ball rolls on the top's far edges all round and
  fails at -90 degrees, where its turn over the sliver carries its contact
  on the cylinder past that face's seam and the walk refuses each step. On
  mitcad#1215's body the seam lay between two faces of the cylinder, where
  1230 changed the contact's face. The time the trace gave ("cut short after
  25.6 s") is the fillet's share running out on its worker, not a budget
  that stops 1230. The geometry cases of mitcad#1215 hold the bodies before
  mitcad#1261, which is why `geometry.fillet_roll_over_blend` still passed.
- **The fix: port patch 1370**
  (`third_party/vcpkg-ports/docs/fillet-rolling-ball.md`), in two parts,
  neither enough alone. 1230's change of face also takes the seam of a
  face closed round its periodic surface: the contact goes on in the same
  face on the seam's other curve, and the piece before ends on the seam
  with the walk's direction as its vector. And a turn about the
  restriction's end that an earlier walk found is found again when that
  walk is made again with a quarter of the step. 1230's bodies round as
  before.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `49ccc315` 36 Fillet10 | 1 / 1 parametric, verified, edges read by their names, on the replay's body (1370) | |
| `e41d24ac` 36 Fillet10 | 1 / 1 parametric, verified, edges read by their names, on the replay's body (1370) | |
| `49ccc315`, `e41d24ac` 34, 35 | 2 / 2 parametric each, as before | |
| `49ccc315`, `e41d24ac` 30, 31 | 0 / 2 each, as before | #30's three edges give a self-intersecting wire; #31's circular pattern of it removes none of the file's material |

The designs imported alone (release build): `49ccc315` 42 / 1 / 2 (before
the fix 41 / 1 / 3), `e41d24ac` 48 / 0 / 2 (before 47 / 0 / 3), both as
after mitcad#1215. `f3d.corpus_designs` now names `49ccc315` with #34 to
#36 parametric and #30 and #31 falling back. Test:
`geometry.fillet_roll_over_blend` on the cases `fillet-roll-over-seam` and
`fillet-roll-over-seam-2` of `MITCAD_GEOMETRY_CASES` (the replay's bodies
before item 36, the fillet failing without 1370).

## The final body's extra faces traced item by item (mitcad#1349)

After mitcad#1347, `5ef2dbd5` imports with no item on the exact retry, and
its final Body9 has 238 faces against the file's 229 (volume -0.0019 %).
Traced with the dressup dump of every item of the bar's component
(`MITCAD_IMPORT_DRESSUPS_ITEMS`), each result's faces matched against the
stored state after it (surface type, area, centre), and OCCT's fillet alone
on the replay's bodies and on the stored states (OCCT built from the port).
Nothing is fixed here; the causes, for the follow-ups:

| Item | Faces, replay / file (new faces) | Cause |
|---|---|---|
| 37 Fillet11 (radius 0.8) | +10 / +10 | built 0.1 % smaller (the dressup's shrink retry): OCCT fails at 0.8 exactly |
| 38 Fillet12, 39 Fillet13 | +1 / +2, +2 / +1 | the file's two ends of item 38 differ (round 15); even again after 39 |
| 87 Fillet27 (radius 0.2) | +23 / +10 | the fin top's arc-to-stretch transitions: 13 faces more |
| 88, 89 | +7 / +7, +4 / +4 | |
| 90 Fillet25 (radius 0.86) | +3 / +7 | the file's own definition fails on the replay's body; an inferred smaller set is taken |
| 91 to 95 | as the file's | |

So the 9 faces are item 87's 13 less item 90's 4.

- **Item 87, the first and largest.** The fin's top runs as arcs (cylinders)
  and spline stretches; item 86 chamfers the arcs' edges (cones), with a
  small transition piece of the chamfer (a B-spline face 0.35 to 0.43 mm²)
  between each cone and the root's chamfer beside the stretch, three per
  side. Item 87 rounds the top's edges with 0.2 along the whole chain. At
  each transition OCCT's walk along the stretch rolls its side contact over
  the transition piece: two walked pieces between the top and that piece
  (F119 and F120 by the dump's indices: 0.015 and 0.069 mm², split at a
  section of the same two faces) and the piece's trimmed remainder, then the
  arc's torus from the arc's crease on; at one transition a sliver of
  0.0008 mm² more. The file has one face there: the transition piece itself,
  on its own surface (every sample of the file's face within 1e-6 mm of the
  piece's surface before the item), grown round the roundings' ends; the
  stretch's rounding (on the root's chamfer, extended) and the arc's torus
  (run on past the crease) are both cut by that surface, and the top keeps
  its edge with the piece along x = ±0.237 (where the chamfer meets it)
  up to the cut. The replay's faces there lie within 0.012 mm of the
  file's (0.058 mm from the piece's surface). OCCT gives the same 147 faces
  on the file's own state 57, so the operation is the cause, not the replay
  before it. Needed: the rounding at such a transition cut by the transition
  piece's surface, the piece extended over the gap (as 0531 and 0940 do for
  a chamfer or a rounding wider than a narrow face), instead of the ball
  rolled over it.
- **Item 90, a knock-on.** The file's own definition (six edges between the
  fin's narrow side strips and the root's chamfer, radius 0.86) rounds those
  strips into tori over the same transitions and changes the transition
  pieces again; on the replay's body (with item 87's extra faces) OCCT fails
  it (one contour in error, one walk failing on an edge), on the stored
  state 60 it builds (153 faces, which the checker finds invalid). The
  import takes the edges state 61 shows gone near the fin's end instead
  (inferred), 3 new faces against the file's 7. To be tried again once item
  87's transitions are the file's.
- **Item 37, the largest deviation (0.064 mm), not a face count.** The pocket
  floor's outline rounded with 0.8 passes the concave wall arc c31 of radius
  0.4 (the floor square to its axis). With the radius exactly twice the
  arc's, the walk along that arc cannot leave its first section: its section
  condition (the contacts' midpoint on the plane normal to the guide) holds
  for every ball round the arc, as that midpoint lies on the arc's axis,
  which every normal plane of the circular guide contains. The solver
  returns the start section at every step, whose contact on the wall lies on
  the wall's boundary, and the walk halves its step to nothing (at 0.79999
  and 0.80001 it builds). The same on the stored state 21. The dressup's
  shrink retry builds it at 0.7992; its corner faces at the arc lie 0.024 mm
  (x = 7) and 0.064 mm (x = -7) off the file's, the walk near that
  singularity not being symmetric, and the cylinder and torus beside them
  end shorter (1.829 against 1.926 mm², 2.396 against 2.455 mm²). The
  file's corner faces there are not rolling-ball envelopes of the floor
  (sample points offset by the radius along the normal lie up to 0.2 mm
  from the radius above the floor), so the walk's own result at 0.8 is not
  known to be the file's either.

Re-checked, unchanged: item 88 (the file makes four of its faces analytic,
cylinders and tori of 1, where OCCT walks them), item 90's corners, item
94's corners at (±6.6, -11.8, 9.0). The design's fields (since mitcad#4252
its row file in `tools/cli/f3d-designs/`) are unchanged.

### Item 87's transitions cut by their pieces (port patches 1350 to 1352)

- **Item 87.** The crease between the root's chamfer and each transition
  piece is concave by 5.1 degrees, under the tenth of a radian OCCT takes
  for tangent, so the walk crossed it as smooth: a piece over the
  transition piece, the ball rolled on the crease, then the stretch's
  rounding. Port patch 1350 (`third_party/vcpkg-ports/docs/fillet-replay-1350-1352.md`)
  cuts such a walk by the transition piece instead: the arc's torus runs on
  past its end, cut by the stretch's top and by the piece up to where those
  cuts meet (on the top's line with the piece, x = ±0.237); the stretch's
  rounding is cut by the piece from where its contact on the root's chamfer
  crosses the crease up to where its contact on the top leaves the piece's
  material; the pieces between are dropped and the piece grows over the gap
  up to the top. On one side the last arc's torus at the fin's end was
  walked (its analytic pieces were dropped at the spine's last end, unlike
  at the first): patch 1351 keeps them, so that its transition is made too;
  patch 1352 makes the piece 1310 adds past the fin's end one face with the
  torus, as in the file. On the replay's body item 87 gives the file's 10
  new faces (124 to 134; 23 before); on the file's state 57 too (134
  faces), its grown pieces and tori within 1e-4 mm of state 58's faces, the
  stretches' walked roundings within 0.0005 mm. Items 88 and 89 follow with
  the file's counts (141 and 145 faces after them, as the file's states).
- **Item 90, retried: still inferred, its own definition fails.** Its six
  edges are those of the fin's side strips (x = ±0.5) with the root's
  chamfer, which is concave there, radius 0.86. Beside the end arc
  (y = -8 to 9.4) the strip is a band of about 0.05 mm under the arc's
  chamfer cone, so the rounding's contact on the strip runs past the
  strip's convex edge with the cone at once; OCCT fails both such contours
  (one in error, the other's walk failing), on the replay's body, which now
  has state 60's faces, and on state 60 itself, where it builds a result
  of 153 faces that the checker finds invalid. So the cause is item 90's own
  rounding over those strips, not item 87 any more; it needs its own
  construction (the file rounds the strips into tori over the transitions
  and changes the transition pieces again). The import takes the edges
  state 61 shows gone near the fin's end, as before: 3 new faces against
  the file's 7.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 87 Fillet27 | 10 / 10 new faces on the replay's body (23 / 10 before); parametric, verified, edges read by their names | |
| `5ef2dbd5` 88, 89 | 7 / 7, 4 / 4 new faces, as before | |
| `5ef2dbd5` 90 Fillet25 | 3 / 7 new faces; parametric, verified, inputs inferred | its own definition fails over the side strips beside the end arc, also on the file's state 60 |
| `5ef2dbd5` 91 to 93, 95 | 22 / 22, 16 / 16, 7 / 7, 6 / 6 new faces | |
| `5ef2dbd5` 94 Fillet23 | 24 / 26 new faces (26 / 26 before, by chance) | its corners at (±6.6, -11.8, 9.0): 2 faces each where the file has 3, as noted above; its ends at z = 15 to 20 are now one cylinder each, as the file's (patch 1352; two faces each before) |
| `5ef2dbd5` final Body9 | 223 / 229 faces (238 before) | item 90's 4, item 94's corners' 2 |

The design imported alone (release build, OCCT with the port's patches):
91 / 1 / 6 of 98 as before (parametric / fallback / skipped). Test:
`geometry.fillet_fin_top_creases` (`test_transitions_cut_by_their_pieces`)
on the case `fin-top-chamfer-rounding` of `MITCAD_GEOMETRY_CASES`.

## A rounding past a concave corner tighter than its ball (mitcad#1371)

`5ef2dbd5` item 30 (Fillet4, radius 3 along a wall's foot on the bar's rod,
the wall's plan arcs of 0.4, 1.25, 12, 1.25 and 0.4, the arcs of 1.25
concave, round 19 above) and the same chain in `99ef321f` (item 14):
traced on the stored bodies before and after the item, with OCCT's fillet
alone and through the import.

- **The file's corner is the concave arc's own rolling ball.** Every
  section of the file's strip and triangle is a circle of radius 1.25 whose
  centre lies 1.75 = 3 - 1.25 from the balls of both roundings (within
  5e-5 mm, the stored faces' fitting): the arc of 1.25 is itself the ball
  of 1.25 rolling between the walls of 12 and 0.4, and the file rolls that
  ball on down, first between the wall of 12 and the rounding along the
  arc of 0.4 (the strip), then between the two roundings (the triangle),
  until the two roundings touch where the ball of 3 touches the rod and
  both walls (P), and its section vanishes. The triangle's curves on the
  roundings are that ball's contacts; the circle between the strip and the
  triangle is its section where its contact on the wall of 12 crosses the
  other rounding's contact there. Round 19's "a look-alike would be a
  substitute" no longer holds: the construction is exact.
- **Port patch 1380** builds it
  (`third_party/vcpkg-ports/docs/fillet-three-face-corner-1380.md`): the
  contour is split at the concave arc, both roundings walk on to the arc's
  edges, and the ball's sections are solved on the walls' and the
  roundings' surfaces. On the stored body before the item the result lies
  on the stored body after it within 0.0012 mm both ways about the chain,
  the change of volume 15.038258 against the file's 15.038261 mm³.
- **Item 30 (`5ef2dbd5`) and item 14 (`99ef321f`): parametric and
  verified, inputs inferred.** The file's edge along the rod is two edges
  (split at x = 0, the mirror's plane), the replay's one, so the edges are
  taken from the history's state; item 31 (Fillet5), which now runs on the
  replay, likewise.
- **Item 38 (Fillet12, 0940's key top) on the replay's body:** its torus
  face lies on a trimmed surface of the torus (the stored body's on the
  torus), where 0940 found no run-on of the torus's junction with an end
  rounding and then put its curve a period off. Port patch 1381;
  parametric on the replay's body, as before on the stored state.
- **`99ef321f` item 22 (Fillet32) on the replay's body:** the sweep's
  join (item 12, `5ef2dbd5` item 28) left an internal edge on the bore's
  cylinder at y = 0, z = 41 from x = ±4.58 to ±7: the sweep's edge lies on
  the cylinder, and OCCT's fuse keeps it in the merged face, bounding
  nothing (the stored bodies have none; the face merge after the boolean
  keeps it too). The outline's rounding over the bore's rim then gave
  self-intersecting wires on the bore's cylinder and the plane beside it.
  The join now takes such edges out of its result (an internal edge that
  bounds no face of the result; `geometry/src/boolean.cpp`): item 22 is
  parametric and verified again on the replay's body.
- **Item 92 (Fillet21, radius 0.3) on the replay's body:** another
  cause. Its body is the file's state 62 within 1e-6 mm (no internal
  edges), but on surfaces parametrized otherwise (cylinders and a torus on
  left-handed axes, planes facing the other way). The rounding of the edge
  at x = 7, y = -11.6155 from z = 20 to 24 ends over the sloped plane and
  the cylinder of 13.5 below, past a 0.12 mm edge: OCCT builds the same
  rounding face, then rebuilds the sloped plane and the cylinder wrong
  (the cylinder's new wire runs to z = -175), with or without 1380; the
  same rounding builds valid on the file's faces, and making the
  replay's faces direct (`ShapeCustom::DirectFaces`) does not help. The
  same edge at x = -7 builds. A 12-face piece of each body about the end
  reproduces it. Before, item 30's fallback had brought back the file's
  bodies. Item 92 builds on the file's state 62 (the exact retry, allowed
  in `f3d.corpus_designs`). Left for a follow-up (mitcad#1395 below:
  port patch 1460).
- **`3fe35ae9` item 23** (Fillet6, a chain of 13 edges): parametric,
  verified, edges read by their names (was a fallback in the walk); its
  state within 8.6e-7 mm. Sketch9 after it now keeps 4 of its 20 linked
  curves (splines along the new rounding's edges) as fixed reference
  geometry, where they followed the stored state's edges before.
- **The other items of the ticket's table** fail as before, the faulty
  contour's faces probed on OCCT's fillet alone with the patch (the faces'
  smallest radii of curvature at each chain edge, against the ball's):
  - `7dab3af4` 26 (radius 1.5): a chain over a cylinder of 2 and two arcs
    of 1.2, tighter than the ball, with a line of 0.85 between them: two
    such corners a short line apart, which 1380 does not split (a
    neighbour of an arc must be the next arc's wall). Possibly this class;
    a follow-up. (Not this class: the arcs of 1.2 are convex, the walk's
    guide folds in the acute corner; built since mitcad#1396, *A rounding
    along an acute corner whose edge turns towards the ball* below.)
  - `7dab3af4` 29 (radius 3): an edge between two earlier roundings of
    1.5, then a line, then an edge between two of 2.5: the rounded edge's
    own faces tighter than the ball, not a corner of a chain.
  - `d498ea9d`, `eecf90bd` 63 (radius 1): a chain on a cylinder of 22.75
    past a torus of 0.5 and B-spline faces of 0.496 (earlier roundings
    tighter than the ball, not cylinders): 1380 takes a cylinder only.
  - `0b758b01` 156 (radius 5): a line and an edge of 1 to a torus of 10,
    no face tighter than the ball; not this class, not traced further.
  - `f2365b3e` 15 and `6f05020f` 8 (radius 1): chains along earlier
    roundings of the same radius 1; not this class.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 30 Fillet4 | 1 / 1 parametric, verified, inputs inferred; new faces within 0.0012 mm of the file's (1380) | inputs inferred: the file's rod edge is split at x = 0 |
| `99ef321f` 14 Fillet4 | 1 / 1 parametric, verified, inputs inferred (1380) | as above |
| `5ef2dbd5` 31; `99ef321f` 15 | 2 / 2 parametric, verified, inputs inferred (read before, on the stored state) | as above |
| `5ef2dbd5` 38 Fillet12 | 1 / 1 parametric on the replay's body (1381) | |
| `5ef2dbd5` 92 Fillet21 | 1 / 1 parametric, on the file's state 62 (on the replay's before) | OCCT rebuilds the faces at the rounding's end wrong on the replay's faces (follow-up) |
| `99ef321f` 22 Fillet32 | 1 / 1 parametric, verified, on the replay's body (the join without internal edges) | |
| `3fe35ae9` 23 Fillet6 | 1 / 1 parametric, verified, inputs read (1380) | |
| `3fe35ae9` 24 Sketch9 | 16 / 20 linked curves following edges (20 / 20 before) | 4 splines along item 23's new edges find no single edge |
| the table's other items | 0 / 7 | above: `7dab3af4` 26 two tight arcs a short line apart (follow-up), the others other classes |

The designs, each imported alone (release build, OCCT with the port's
patches; parametric / fallback / skipped, before → after): `5ef2dbd5`
91 / 1 / 6 → 92 / 0 / 6 of 98 (history items matched 65 → 66; Body9's
volume -0.0021 % → +0.0001 % of the file's, 223 → 227 faces against
229); `99ef321f` 19 / 3 / 1 → 20 / 2 / 1 (+1 partial, as before; item
14 parametric; Body1 -0.0021 % of the file's as before, 153 faces against
150); `3fe35ae9` 25 / 3 / 0 → 26 / 2 / 0. Tests:
`geometry.fillet_three_face_corner` (synthetic, and the cases
`three-face-corner` and `fillet-trimmed-torus` of
`MITCAD_GEOMETRY_CASES`); `geometry.suite.boolean`
(`test_join_leaves_no_internal_edge_on_a_face`, synthetic);
`f3d.corpus_designs` (`5ef2dbd5`).

## The fin's side strips rounded past their edges (mitcad#1388)

`5ef2dbd5` item 90 (Fillet25, radius 0.86), the remainder of mitcad#1349.
The fin's sides keep strips about 0.05 high (the planes x = ±0.5) between
the arcs' chamfer (cones, item 86) and the root's chamfer (item 85: a cone
in the file, a spline 0.003 mm off it in the replay). Each strip's far edge
is its edge with the arc's cone (a circle) and, at each end, its edge with
a transition piece of that chamfer, tangent to the cone there, narrowing to
the strip's point; beside the fin's end arc the strip's other end is the
fin's end face.

- **The file's construction.** State 61's new faces were matched against
  state 60 by surface, area and centre: at each strip a torus of minor
  radius 0.86 coaxial with the cones (major radius 23.986, its centre
  circle at x = ±1.285), the ball rolling on the strip's edge with the
  arc's cone (ρ 24.337 at x = ±0.5) and touching the root's chamfer along
  the circle x = ±0.626, past the edge's ends on along its circle up to
  where the transition piece, grown down to that contact, cuts it. Beside
  the end face the ball rolls on the strip's edges with that face (four
  walked faces, down to the strip's point). The rim round the fin's end
  (seven edges) is rounded too. Net 7 new faces: 10 new, the 3 strips
  gone.
- **The definition cannot give state 61.** The file's decoded definition
  names six edges: both strips beside the middle arc and both beside the
  end arc. State 61 leaves the strip beside the end arc at x = 0.5 sharp
  and rounds the rim, which the definition does not name (round 11 of
  mitcad#343 found the same). So the item can only be the inferred set,
  as before.
- **First deviation: item 86's chamfer.** On the replay the transition
  piece met each strip in two spline edges (a vertex of the chamfer's
  pieces, 0.026 mm from the cone), where the file has one edge. The
  ball's end piece then rolled on the short edge and the corner at the
  strip's point left the piece out (an open result), or the stripe's ends
  failed. The dressup joined such piece vertices of a chamfer for lines
  and circles only; it now concatenates two splines too
  (`join_at_turn_stops` with `piece_vertices`, `geometry/src/dressup.cpp`).
- **Then the walk itself (port patch 1420).** On the file's state 60
  OCCT's fillet of the eleven edges state 61 lost gives the file's 152
  faces: the walk coming along the arc's edge fails past its end on the
  transition piece's edge, and 0904's roll-on past the end makes the
  file's torus. On the replay's body (the root's chamfer a spline) the
  walk of the strip beside the end arc started beside the strip's point
  or rolled on along the transition piece's edge into it, and failed in
  both orders of its edges. Patch 1420
  (`third_party/vcpkg-ports/docs/fillet-fin-end-strips-1420.md`) takes
  such a start only where there is no other, drops the pieces rolled on
  the transition piece's edge (it goes on tangentially from the cone; the
  end face does not, and keeps its pieces) and rolls the blend on along
  the circle, and does not complete the first end's walk back forward.
- **The import's guess.** The edges state 61 lost were tried with the
  rim's edges alone first (those whose midpoint lies as far from the
  state as the ball's depth leaves): 3 new faces, the strips' absence
  within the corner allowance (up to 0.044 mm), accepted. The strips' own
  edges lie only 0.022 to 0.053 mm from state 61, the ball rolling on the
  strip's far edge. The guesses now try first, where there are such edges,
  those edges with the concave ones whose dressup the state has at any
  distance (`core/import-replay/src/features.rs`): the eleven edges, the
  file's state within 2.2e-5 (3.0e-5 with the rim alone).

Every new face of item 90 lies on the file's within 0.003 mm (the
transition piece grown at one strip's end 0.0055 mm off, the root's spline
deviation), and the file's new faces on it within 0.0026 mm.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 90 Fillet25 | 7 / 7 new faces, within 0.003 mm of the file's (3 / 7 before); parametric, verified, inputs inferred | its definition names the strip at x = 0.5 that state 61 leaves sharp and not the rim it rounds |
| `5ef2dbd5` final Body9 | 227 / 229 faces (223 before), volume 5.7e-7 relative | item 94's corners (mitcad#1389) |

The design imported alone (release build, OCCT with the port's patches and
1420, after mitcad#1371): 92 / 0 / 6 of 98 (parametric / fallback / skipped), items
84 to 95 parametric. Test: `geometry.fillet_fin_end_strips` on the case
`fin-end-strips` of `MITCAD_GEOMETRY_CASES`.

## A rounding along an acute corner whose edge turns towards the ball (mitcad#1396)

`7dab3af4` item 26 (Fillet14, radius 1.5), left by mitcad#1371 as two
concave arcs of 1.2 a short line apart. Traced on the stored bodies before
and after the item (history states 17 and 18) with OCCT's fillet alone.

- **The chain.** A plate with two rails on it, both sides of a mirror, run
  into end walls standing at 45 degrees to the rails. Each rail is 3 wide,
  its foot rounded with 2 on its inner side and its top with 1.2 on both
  sides, a flat of 0.6 between (0.85 along the wall). The item rounds each
  wall's foot over the plate and up round the rail's profile: seven edges a
  side, all concave. The arcs of 1.2 are the rail's top roundings, convex:
  not 1380's class.
- **The file's construction.** The ball of 1.5 rolling all along: cylinders
  over the plane faces, walked faces over the foot rounding and the top
  roundings, the two sides mitred where the walls meet. State 18 has 14 new
  faces.
- **The fault.** OCCT's walk failed past the rail's inner side, over the
  foot rounding, also on the stored body. The walk's guide is the edge on
  the wall, which turns round the foot rounding with a radius of curvature
  of 1.41 at the rail's side, while in the corner of 45 degrees the ball
  lies 2.6 radii from it: its normal planes turned back past the ball, and
  every step went back up the rail's side (from radius 1 up; at 0.5 the
  walk went through).
- **Port patch 1440**
  (`third_party/vcpkg-ports/docs/fillet-acute-turn-1440.md`): such a walk
  between two pieces is guided along the balls' centres, a cubic from the
  ball before it to the ball after it. On the stored body before the item
  the result lies on the stored body within 0.001 mm and the stored body on
  it within 0.0046 mm (its foot faces' own fit), along both chains.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `7dab3af4` 26 Fillet14 | 1 / 1 parametric, verified, edges read by their names (1440) | |
| `7dab3af4` 29 Fillet17 | 0 / 1, fallback as before | another class (mitcad#1371's list): the rounded edge's own faces tighter than the ball |

The design imported alone (release build, OCCT with the port's patches and
1440): 30 / 0 / 2 / 0 → 31 / 0 / 1 / 0 of 32 (parametric / partial /
fallback / skipped). Test: `geometry.fillet_acute_turn` (synthetic, and the
case `acute-concave-turn` of `MITCAD_GEOMETRY_CASES`).

## A rounding's end over a groove on faces parametrised otherwise (mitcad#1395)

`5ef2dbd5` item 92 (Fillet21, radius 0.3), the follow-up of mitcad#1371:
on the replay's body its rounding of the edge at x = 7, y = -11.6155 from
z = 20 to 24 gave an invalid body (350 mm³ short), and the item built only
through the retry on the file's exact state (state 62). Traced with OCCT's
fillet alone on the replay's body and on state 62, then on a piece of each
about the rounding's end (the body's common with one box, 9 faces).

- **The end.** Beside the slot's wall a groove of radius 13.5 (a cylinder
  about the z axis) is cut from z = 20 to 22, 0.12 mm short of the plate's
  side: the rounding's contact on the wall (x = 6.7) lies in the groove
  there, and its lower end is cut by the sloped face, the groove's
  cylinder and the groove's top in turn (`PerformIntersectionAtEnd`).
- **The first deviation.** The cut along the groove started from the
  crossing of the rounding with the sloped face's edge with the groove (an
  ellipse), evaluated on the edge's p-curve on the cylinder. On the
  replay's body that ellipse runs from 5.75 to 6.82 on its curve, past the
  end of its first period (state 62's from 2.61 to 3.68, its cylinder on a
  right-handed axis): the crossing came at 0.53 for 6.81, and the
  p-curve, a B-spline, was evaluated outside its range, 195 mm down the
  cylinder's axis. Port patch 1460
  (`third_party/vcpkg-ports/docs/fillet-end-periodic-edge-1460.md`) takes
  the crossing in the edge's period. Both pieces then round alike, valid,
  7.067254 mm³ each; on the whole replay's body the rounding is valid, 182
  faces as on state 62.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 92 Fillet21 | 1 / 1 parametric, verified, inputs read, on the replay's body without the retry (1460) | |

The design imported alone (release build in the Windows VM, OCCT with the
port's patches and 1460): 92 / 0 / 6 of 98 as before, no item through the
retry on the exact state; item 92's change of volume as the file's
(difference 0). The final Body3 is now 1.0e-5 below the file's volume
(5.7e-7 above before), 227 faces against 229 as before: the replay's body
before item 92 lies 0.0043 mm off state 62 on one face (an earlier item's
input, mitcad#1346 above), which the retry had hidden. `f3d.corpus_designs`
no longer allows the retry for #92. Test:
`geometry.fillet_end_reversed_faces` on the case
`fillet-end-on-reversed-faces` of `MITCAD_GEOMETRY_CASES`.

## Roundings through the mitres of earlier roundings; a corner's faces named (mitcad#1397)

The other items of mitcad#1371's table that fell back with "the geometry
kernel's walk between the two faces fails", and the sketch after
`3fe35ae9` item 23. Each traced with the dressup dump and OCCT's fillet
alone (TKFillet built from the port, with probes) on the replay's body
before the item and on the history's stored body; each design imported
alone in the Windows VM.

- **`f2365b3e` item 15 (Fillet5, radius 1) and `0b758b01` item 144
  (Fillet24, radius 1): parametric and verified (port patch 1490).** A
  block's top edges were rounded with 1 without its vertical edge; their
  cylinders meet in a mitre tangent to the vertical edge, and the item
  rounds the vertical edge with 1, its chain taking the mitre, over which
  the ball stays put (its centre on both cylinders' axes) down to an eighth
  of it. One corner built, the other failed: their vertical edges run
  opposite ways, and where the spine runs from the top down the mitre's
  piece is walked back to the spine's first end, whose largest step was a
  fifth of the guide's extension (0.0038 on a guide of 1.91) where the
  forward walk's is 0.096. The contacts leave the cylinders' edges
  tangentially and stayed on them within the tolerance at every first step
  tried. 1490
  (`third_party/vcpkg-ports/docs/fillet-walk-back-step-1490.md`) takes the
  walk's stretch from its start to that end. Item 15's change of volume
  -18.312845 against the file's -18.3127 mm³ (the replay's input 0.013 mm³
  off the stored state's, an earlier item's); item 144 the same kind of
  chain down a slot's corner (the ticket's `0b758b01` #156 was parametric
  already on dev). `f2365b3e`: 19 / 1 / 0 → 20 / 0 / 0 of 20 (parametric
  / fallback / skipped); `0b758b01`: 226 / 10 / 20 → 227 / 9 / 20 of 256,
  every other item as before.
- **`3fe35ae9` item 24 (Sketch9): 20 / 20 linked curves as projections
  (16 / 20 before).** Its four kept-fixed curves are splines along the
  edges of item 23's corners, where port patch 1380 closes a concave
  rounding past a tight arc with the arc's own ball. Those faces are
  generated from the arc's edge, which 1380 takes out of the contours, and
  the dressup named only the faces generated from contour edges: the
  corner's faces and their edges had no names, and the chain search skips
  unnamed edges. The dressup now names the faces generated from any named
  edge of the body outside the contours after that edge
  (`geometry/src/dressup.cpp`, `name_result`). The sketch's warning about
  an unnamed edge on its face's boundary is gone; `3fe35ae9` 26 / 2 / 0 as
  before.
- **`6f05020f` item 8: ticketed (mitcad#1412).** The same stationary ball
  past mitres of roundings of the radius, on a lid's rims, but past a
  0.014 mm edge between the cone and the vertical rounding: the walk's
  start is reframed past the guide's end, where the contact leaves its
  face, and with the start kept the walker takes the stationary ball's
  sections for the same points. Fails on the stored body too.
- **`d498ea9d` / `eecf90bd` item 63: ticketed (mitcad#1413).** The chain
  along the bore's rim walks until its contact crosses onto an earlier
  rounding of 0.5 (a torus, B-splines of 0.496), tighter than the ball:
  1371's class on faces that are not cylinders, which 1380 does not split.
- **`7dab3af4` item 29: ticketed (mitcad#1414).** An edge rounded with 3
  whose chain runs through mitres of earlier roundings of 1.5 and 2.5: the
  rounded edge's own faces tighter than the ball. Item 26 of that design
  is parametric since mitcad#1396 (port patch 1440).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `f2365b3e` 15 Fillet5 | 1 / 1 parametric, verified, edges read by their names in the file (1490) | |
| `0b758b01` 144 Fillet24 | 1 / 1 parametric, verified, edges read by their names in the file (1490) | |
| `0b758b01` 156 | 1 / 1 parametric, verified (on dev before this ticket) | |
| `3fe35ae9` 24 Sketch9 | 20 / 20 linked curves as projections (16 / 20 before) | |
| `6f05020f` 8 Fillet2 | 0 / 1 | the walk past a 0.014 mm edge into a stationary ball (mitcad#1412) |
| `d498ea9d`, `eecf90bd` 63 Fillet22 | 0 / 2 | a chain past earlier roundings tighter than the ball that are not cylinders (mitcad#1413) |
| `7dab3af4` 29 Fillet17 | 0 / 1 | mitres of earlier roundings tighter than the ball (mitcad#1414) |

Tests: `geometry.fillet_mitre_same_radius` (synthetic: a box's vertical
edges rounded through the mitres of its top edges' roundings, the box
mirrored too so that its spines run from the top down; fails without
1490) and `geometry.fillet_three_face_corner`'s
`test_corner_faces_named` (MitCad's fillet of 1380's case: every face and
edge named, two faces after each concave arc's edge).

## A side's rounding rolled on a lip's edge into a notch (mitcad#1389)

`5ef2dbd5` item 94 (Fillet23, radius 0.2 on 22 edges: the bar's two sides
along their tangent chains), the remainder of mitcad#1349. Each chain
ends at its foot at the vertex V (±6.659, -11.743, 9.003) where a narrow
lip N (the plane y = -11.743, 0.34 wide), the rounding R of the bar's
underside (a cylinder of radius 0.5, tangent to the underside) and the
notch B for a tube (a concave cylinder of radius 13.5 about the bar's
axis) meet. N's edge E with B is a line through V, convex by 29.5
degrees. Dumped with the dressup dump (`MITCAD_IMPORT_DRESSUPS_ITEMS`
naming items 93 and 94: item 94's input and result, states 64 and 65).

- **The file's corner.** State 65's faces there were matched against the
  input by sampling each face's ball centres (a point minus the radius
  along its normal). The rounding between N and R (a B-spline face of
  0.125 mm²) ends at the section where its contact on N reaches E (z =
  9.177). The next face (0.026 mm²) is the ball rolling on E and touching
  R: every centre lies 0.2 from E's line and 0.3 from R's axis (within
  5e-4 mm); the ball's contact on E runs down towards V to z = 9.1426 and
  turns back, and the face ends at the section of that turn. The third
  face (0.0068 mm²) is the same rolling blend past the turn, cut by B from
  the turn's point on E down to the point (6.515, -11.824, 8.955) where
  the blend's contact on R reaches R's edge with B; it ends in that
  point. The underside (29.009 mm²) is untouched.
- **First deviation: the walk at E.** Port patch 0620 rolls a ball on an
  edge its contact reaches before the spine's end, but not on an edge
  holding the end vertex whose face beyond holds it: the walk went on over
  N's surface past E, its contact on R ran past R's tangent edge onto the
  underside before reaching R's edge with B, and the corner cut that blend
  by B. Two faces (a B-spline of 0.166 mm² and a cylinder of 0.0035 mm² on
  the underside), the underside cut; 0.014 mm from state 65 (0.018 mm the
  other way). OCCT does the same on the input with the item's edges alone,
  so the operation is the cause, not the replay before it.
- **When the file rolls.** The chain's other end (z = 19.95) has the same
  three faces (a lip, a rounding of 0.3, the notch), and there state 65
  keeps the blend over the lip's surface past its edge cut by the notch,
  as OCCT makes it (within 2.2e-4 mm). There the walk past the edge closes
  on the notch: its other contact reaches its face's edge with the notch.
  At the foot it does not. Port patch 1430
  (`third_party/vcpkg-ports/docs/fillet-end-edge-turn-1430.md`) walks such
  an end again with the ball rolling on the edge, splits the rolling
  piece where its contact on the edge comes nearest V and cuts the rest by
  the face at the end down to a point; as before where that fails.

Item 94 now gives the file's 26 new faces; about each corner every face of
the result lies on the file's within 0.0011 mm and the file's on it
(areas within 0.0003 mm²; the corner faces 0.125366, 0.025909 and
0.006795 mm² against the file's 0.125117 and 0.125275, 0.025902 and
0.025900, 0.006776).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5ef2dbd5` 94 Fillet23 | 26 / 26 new faces (24 / 26 before), within 0.0011 mm of state 65 about the corners; parametric, verified, edges read by their names | |
| `5ef2dbd5` final Body3 | 229 / 229 faces (227 before), volume 1.2e-5 below the file's (item 92 on the replay's body since mitcad#1395; the corners change it by under 1e-6) | |

The design imported alone (release build, OCCT with the port's patches
through 1490 and 1430): 92 / 0 / 6 of 98 (parametric / fallback /
skipped) as before; the corners' faces within 0.00085 mm of state 65's
both ways. Test: `geometry.fillet_end_edge_turn` on the case
`notch-lip-corners` of `MITCAD_GEOMETRY_CASES`.

## A convex rounding up into the mitre of tighter roundings (mitcad#1414)

`7dab3af4` item 29 (Fillet17, radius 3), left by mitcad#1397. Traced on
the stored bodies before and after the item (the dressup dump of item 29)
with OCCT's fillet alone.

- **The chain.** A wedge's vertical edge (two planes at 90 degrees, its
  tip at x = 0, y = 117.27) on a plate (z = 3), its top z = 43; the
  wedge's foot edges are rounded with 1.5 (item 27, concave), its top
  edges with 2.5 (item 28, convex). The vertical edge's tangent chain takes
  the mitres of both: three edges.
- **The fault.** Over the top mitre the ball of 3 would have to touch the
  two convex cylinders of 2.5 from inside: no section exists, and OCCT's
  walk fails at once (`ChFiDS_WalkingFailure`), on the stored body as on
  the replay's. The foot's mitre is not tight (the ball lies outside the
  concave cylinders) and OCCT walks it as the file does.
- **The file's construction.** The vertical rounding (the cylinder of 3)
  stops at the top of the vertical edge (z = 40.5); one torus, major
  radius 0.5 = 3 - 2.5, minor 2.5, about the same axis, its tube circle
  2.5 below the top, closes the corner: the ball of 2.5 rolled between the
  rounding's end and the top, from the section of one top rounding to the
  other's. The top roundings are cut along those sections, the top along
  the circle of radius 0.5.
- **Port patch 1500**
  (`third_party/vcpkg-ports/docs/fillet-convex-mitre-1500.md`): such a
  mitre at a convex contour's end is left out of the contour, which ends at
  the vertical edge's top, and the torus closes the corner, generated from
  the mitre's edge.

On the stored body before the item the result lies on the stored body
after it within 0.0013 mm and the stored body on it within 0.0014 mm about
the chain (the foot's walked B-spline face, 9.212322 mm² against the
file's 9.212966; the torus, the top roundings and the top as the file's to
1e-6 mm²); the material taken 74.568448 mm³ against the file's 74.574194.
On the replay's body the same within 0.0013 and 0.0014 mm.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `7dab3af4` 29 Fillet17 | 1 / 1 parametric, verified, edges read by their names (1500); new faces within 0.0014 mm of the file's | |
| `7dab3af4` final Body1 | 170 / 170 faces; volume 0.314 mm³ (3.2e-6 relative) below the file's in the import's report (0.206 mm³ below the last state's stored body by the dumps) | the replay's small deviations before item 29 now reach the final body (before, item 29's fallback took the stored body): the changes of items 21, 22, 25, 26, 27 and 28 differ from the file's by 0.004 to 0.165 mm³ each (item 26's walked foot faces add 0.165 mm³ less), 0.188 mm³ in all before item 29; item 29 takes 0.026 mm³ more on the replay's body than the file (on the stored body 0.006 less) |

The design imported alone (release build, OCCT with the port's patches
through 1430 and 1500): 31 / 0 / 1 / 0 → 32 / 0 / 0 / 0 of 32
(parametric / partial / fallback / skipped); modeling inputs 19 → 20
read, 1 inferred, 1 unknown. Test: `geometry.fillet_convex_mitre`
(synthetic, MitCad's naming, and the case
`convex-mitre-tighter-roundings` of `MITCAD_GEOMETRY_CASES`).

## A hub's foot rounded past the rims of holes that touch it (mitcad#1413)

`d498ea9d` and `eecf90bd` item 63 (Fillet22, radius 1 on nine edges: a
hub's foot on a flange, three tangent chains between holes), the
remainder of mitcad#1397. Two holes of radius 1.5 touch the hub (a
cylinder of radius 22.75), each at a vertex T on the foot; each hole's rim
was rounded with 0.5 by item 61 (which falls back, so the stored state is
item 63's input): a torus round the hole and, on each side of T, a
B-spline face along the foot between the torus and the hub, tangent to the
torus and bending towards a ball of 1 more sharply than the ball. Traced
with the dressup dump (`MITCAD_IMPORT_DRESSUPS_ITEMS` naming items 61 to
63) and OCCT's fillet alone on the stored state before the item.

- **The file's ends.** The stored body's rounding rolls the ball of 1 on
  over the rim's torus, its own surface past the edge where the B-spline
  face begins (every ball centre 1 from the hub and 1.5 from the torus's
  centre circle), cuts the blend by the B-spline face from the crossing,
  and ends it in a point on the foot's edge where the cut meets the
  contact on the hub, 0.29 short of T; the edge stays sharp from there to
  T. Four such ends, two at each hole.
- **First deviation: the walk at the crossing.** The walk's contact on
  the flange reached the torus and then the B-spline face, onto which
  OCCT's walk reframed (a face along the spine, which 0160's test of a
  face the ball cannot touch leaves to the walk); no ball of 1 rolls on
  it, and the contour failed, on the stored state and on the replay's body
  alike. Not 1380's class: no smaller ball closes a corner here.
- **Port patch 1530**
  (`third_party/vcpkg-ports/docs/fillet-tight-tangent-end-1530.md`): the
  walk stops at such a crossing; 0074's walk on past the end rolls the ball
  on over the torus's surface, the piece is cut by the B-spline face
  section by section from the tangential crossing (where the surfaces'
  intersection stopped 0.006 mm short), and the stripe ends in a point on
  the foot's edge; no corner at T, where both stripes end in points short
  of it.

On the stored body before the item the result lies on the stored body
after it within 0.0015 mm and the stored body on it within 0.0015 mm
about both holes, the four end points on the stored body's vertices; the
material added 2.554215 mm³ against the file's 2.548359 (integrated to
1e-7). Each such end has two faces where the file has one (the walked
piece up to the section through the crossing and the cut piece after it,
1.547501 and 0.052383 mm² against the file's 1.599656).
On the replay's body (item 62's result on item 61's stored state) the
same: within 0.0015 mm about both holes, the material added 2.554251 mm³.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `d498ea9d` 63 Fillet22 | 1 / 1 parametric, verified, edges read by their names (1530); new faces within 0.0015 mm of the file's | |
| `eecf90bd` 63 Fillet22 | 1 / 1 parametric, verified, edges read by their names (1530); new faces within 0.0015 mm of the file's | |
| `d498ea9d`, `eecf90bd` final body of item 63 | 207 / 203 faces; volume 2.9e-6 relative (0.033 mm³) above the file's | four faces more: each of the four ends is the walked piece and the cut piece where the file has one face (one face since mitcad#1418, below); the volume: item 62 takes 0.026 mm³ less than the file (14.122420 against 14.148857 mm³ on its stored input), item 63 adds 0.006 mm³ more; before, item 63's fallback took the stored body |

Both designs imported alone (release build, OCCT with the port's patches
through 1500 and 1530): 99 / 11 / 10 → 100 / 10 / 10 of 120 (parametric /
fallback / skipped), 68 → 69 verified; no other item changed. Test:
`geometry.fillet_tight_tangent_end` on the case `hub-foot-tight-rim-ends`
of `MITCAD_GEOMETRY_CASES` (OCCT's fillet cannot make the holes' earlier
rim roundings on a body of its own solids: no synthetic body).

## A lid's rims rounded through the mitres of roundings of their radius (mitcad#1412)

`6f05020f` item 8 (Fillet2, radius 1 on the lid's two rims), left by
mitcad#1397. Traced with the dressup dump of item 8 (the replay's body
before it, the stored states before and after it) and OCCT's fillet
alone, TKFillet built from the port with probes.

- **The chains.** A D-shaped post under a lid: a cone (45 degrees, radius
  20 at z = 25 to 23 at z = 28), a cylinder of 23 up to the top at z = 30,
  cut by the plane y = 0. Item 7 rounded the edges with the flat side with
  1: at each end a vertical cylinder (axis 1 inside the flat side), a
  cylinder along x under the top and a walked rounding between the flat
  side and the cone, which meet in mitres. Each rim's tangent chain runs
  past a short edge (the cone's with the vertical cylinder, 0.014 mm; the
  top's, an arc of 0.045 mm) through the mitre to the flat side.
- **The file's corners.** A torus of 22 / 1 along each rim and at each
  corner a sphere of 1 centred on the vertical cylinder's axis where the
  torus's centre circle meets it: (±21.977, 1, 28.414), 0.818 mm², and
  (±21.977, 1, 29), 1.616 mm² (pi / 2 + asin(1 / 22)). Over the short edge
  and the mitre the ball stays put, its centre on both earlier roundings'
  axes.
- **The fault** (on the replay's body and on the stored body alike). The
  rounding's conditions leave a ball that stays put between two tubes of
  its radius a freedom (a singular Jacobian), along which every solver
  slid: the walk's start was reframed past the guide's end, its contacts
  ran out of their faces or stood still. With the section taken in the
  guide's normal plane (a first round of 1520) the cone rim
  walked, but its approximation took the walk's points solved again (they
  slid) and its ends, found otherwise, a little apart along the tubes: it
  cut the sections up to its limit and ended 0.0146 off the contact (an
  invalid p-curve). At the top the short arc between the top and the
  vertical cylinder was a particular case, a torus of no tube circle (a
  sphere piece touching the top at one point); the walked piece after it
  took the top for its second face and could not leave it.
- **Port patches 1520 and 1521**
  (`third_party/vcpkg-ports/docs/fillet-stationary-ball-1520.md`): the
  walk, its start and the approximation take the section in the guide's
  normal plane, the approximation at every parameter and with the
  parameters along the tubes of one point of the walk; a contact that
  stays where it was on its face's edge has not left the face; the short
  arc at the top is walked with the mitre (no particular case where the
  torus would have no tube circle); a contact that is one point runs along
  no edge.

On the replay's body before the item both rims round, valid: every face
of the result within 2.5e-4 mm of the stored body after the item and the
stored body's within 2.5e-4 mm of the result, the volume 0.0103 mm³ above
the stored body's; the corner pieces lie on the ball's spheres within
2.5e-6 mm. On the stored body before the item the top rim builds and the
cone rim does not: the file's walked rounding there is no tube of the
ball's radius within the patch's thousandth at the walk's start (the
centre seen from the contact moves at 2.4 % of the contact's speed, on
the replay's rounding at 1.5e-5), so its ball is not seen as staying put.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `6f05020f` 8 Fillet2 | 1 / 1 parametric, verified (change of volume as the file's), edges read by their names (1520, 1521) | |
| `6f05020f` final Body1 | 48 / 47 faces; volume 2.6e-8 relative from the file's | one corner's sphere piece (the top rim's at x > 0) is two faces, split along a section of the piece; the file's is one |

The design imported alone (release build, OCCT with the port's patches
through 1521): 11 / 0 / 1 / 0 → 12 / 0 / 0 / 0 of 12 (parametric /
partial / fallback / skipped), items 9 to 11 after it verified on the
replay's bodies. Test: `geometry.fillet_stationary_ball` (synthetic lids,
and the case `lid-rim-stationary-ball` of `MITCAD_GEOMETRY_CASES`).

## One face at each end of the hub's foot rounding (mitcad#1418)

The follow-up of mitcad#1413: with port patch 1530, `d498ea9d` and
`eecf90bd` item 63 gave each of its four ends at the smaller holes two
faces where the stored body has one B-spline face (the final body 207
faces against the file's 203).

- **The pieces.** The stripe's last walked piece runs from the section
  where the contact on the flange reaches the rim's torus up to the section
  through the crossing onto the B-spline face along the foot (1.14 along
  the spine); 1530 walked the blend on from that piece's end section over
  the torus's surface, cut it by the B-spline face, and kept the two
  pieces on surfaces of their own. Both are the same ball of 1 rolling
  between the hub and the torus's surface (within the torus face before
  the crossing, beyond it after): one surface through both, as the file's
  face.
- **Port patch 1540**
  (`third_party/vcpkg-ports/docs/fillet-tight-tangent-end-1530.md`): at
  such an end the blend is walked from the last piece's other end on
  through the crossing to the end (its contact line passes within 2.3e-6
  mm of the piece's end point on the torus's edge); the piece becomes that
  walk up to the section through the crossing and the cut piece the rest,
  on the same surface, which OCCT's fillet builds as one face. Where that
  walk does not pass through the crossing, the ends stay as with 1530.

On the stored body before the item: 203 faces as the stored body after it;
each end's face 1.599877 mm² against the stored body's 1.599638 and
1.599010; the result on the stored body within 0.0014 mm and back within
0.0014 mm about both holes. On the replay's body (item 62's result) the
same faces and areas, within 0.0015 mm both ways about both holes.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `d498ea9d` 63 Fillet22 | 1 / 1 parametric, verified, edges read by their names; four ends 4 / 4 one face as the file's, within 0.0015 mm | |
| `eecf90bd` 63 Fillet22 | 1 / 1 parametric, verified, edges read by their names; four ends 4 / 4 one face as the file's, within 0.0015 mm | |
| `d498ea9d`, `eecf90bd` final body of item 63 | 203 / 203 faces (511 edges, 515 before); volume 2.9e-6 relative (0.033 mm³) above the file's | the volume: item 62 takes 0.026 mm³ less than the file (mitcad#1419), item 63 adds 0.006 mm³ more |

Both designs imported alone (release build, OCCT rebuilt from the port
with 1530 and 1540): 100 / 10 / 10 of 120 (parametric / fallback /
skipped), 69 verified, as before; the final bodies differ from the file's
only in the volume above. Test: `geometry.fillet_tight_tangent_end` checks
each end's face against the stored body's area (within 1 %) and the
result's number of faces (207 without 1540).

## A boss's rim rounded down to its foot's rounding (mitcad#1419)

`d498ea9d` and `eecf90bd` item 62 (Fillet21, radius 1.5 on one edge: the
top rim of a boss of radius 5 that stands 2 high on a plate), the
remainder of mitcad#1413: with item 63 parametric, item 62's deviation
reached the final body. The plate covers only part of the boss's foot,
which an earlier item rounded with 0.5 where the plate is; past the
plate's side the boss's wall runs on. Traced with the dressup dump
(`MITCAD_IMPORT_DRESSUPS_ITEMS` naming items 61 to 63; item 61 falls
back, so its stored state is item 62's input) and OCCT's fillet alone on
the stored state before the item.

- **The file's rounding.** The rim's torus (R 3.5, r 1.5) all round, the
  material taken the whole rim's rounding (14.152911 mm³; the formula
  14.152809). Its contact on the wall, 0.5 above the plate, runs along
  the foot rounding's edge where the plate is: there the two roundings
  share that edge, and the wall keeps only its part past the plate's side
  (one face of 25.929328 mm²).
- **First deviation: the wall's strip of no width.** OCCT's analytic blend
  is one piece along the whole circle (0014 hatches a contact on its
  face's boundary a little inside the face). The wall was cut along the
  whole circle and kept the strip between it and the foot rounding's
  edge, of no width: its wire held both and intersected itself, and the
  shape was not valid. The closed contact's start on the wall's seam was
  cut 1e-4 above the contact (the moved line's parameter), a gap in the
  wire. OCCT alone on the stored body took 14.147664 mm³ (5.2e-3 short);
  the import's result (the invalid shape repaired) 14.125564, 0.027 short,
  every face on the file's surfaces: no radius, edge set or construction
  differed.
- **Port patch 1560**
  (`third_party/vcpkg-ports/docs/fillet-rim-down-to-foot-1560.md`): the
  contact is split at the ends of the edge it runs along, the part along
  the edge a blend on that edge with the foot's rounding beyond it; the
  seam is cut at the contact's own point.

On the stored body before the item: valid, the material taken 14.152982
mm³ against the file's 14.152911 (5.0e-6 relative), every new face on the
file's within 1e-6 mm (the wall's rest as two faces split at its old seam,
24.745720 and 1.183608 mm², where the file has one; the import's result
has the file's faces). In the import of both designs item 62's result
lies on the stored body after it within 8e-9 mm (3.2e-6 before), its
volume 5e-5 mm³ off the file's (0.027 before).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `d498ea9d` 62 Fillet21 | 1 / 1 parametric, verified, edges read by their names (1560); volume 5.0e-6 relative off the file's on its stored input (target 1e-4); new faces within 1e-6 mm of the file's (target 0.01) | |
| `eecf90bd` 62 Fillet21 | 1 / 1 parametric, verified (1560); the same | |
| `d498ea9d`, `eecf90bd` final body of item 63 | 207 / 203 faces; volume 5.2e-7 relative (0.006 mm³) above the file's, 2.9e-6 (0.033 mm³) before | the four ends of mitcad#1413 (the walked piece and the cut piece where the file has one face) and item 63's 0.006 mm³ more; item 62 now takes the file's volume |

Both designs imported alone (release build, OCCT with the port's patches
through 1530 and 1560): 100 / 10 / 10 of 120 (parametric / fallback /
skipped), 69 verified, as with 1530 alone; no item changed outcome. Test:
`geometry.fillet_rim_down_to_foot` (synthetic: the boss on a plate whose
side cuts its foot, fails without 1560).

## A lid's corners one face each, and its rims on the stored body (mitcad#1420)

The rest of mitcad#1412: `6f05020f`'s final body had 48 faces against the
file's 47, and the cone rim of item 8 failed on the stored body before the
item. Traced with OCCT's fillet alone (TKFillet built from the port with
probes) on the replay's body before the item and on the stored body before
it (the dressup dump of item 8).

- **The corner in two faces.** Both top corners came out as two faces,
  0.026460 and 1.590495 mm² (the stored sphere piece: one face of
  1.616266 mm²). The walk over the short arc and the mitre was one piece;
  `ChFi3d_FilBuilder::SplitSurf` split it at the arc's end (spine 1.923757
  of 1.955569), where the contacts lay 1.414 apart. It splits a walked
  blend whose contacts came close (here at the mitre's end on the flat
  side) at the minima of the distance between the contacts, and kept every
  minimum: its test took the derivative of half the squared distance,
  nought at any minimum, for the distance. A ball that stays put keeps its
  contacts a constant distance apart, and the walk's noise made a minimum
  of it. Port patch 1522 splits only where the contacts meet (within the
  distance the walk took for singular): each corner one face of
  1.615949 mm².
- **The stored body's cone rim.** The stored rounding between the flat
  side and the cone is a B-spline whose sections' curvature ripples by a
  few hundredths about the ball's: measured on a grid of its face, the
  centre seen from a point moves at 0.24 % to 2.5 % of the point's speed
  round the section (1.5e-5 on the replay's rounding), and the centres lie
  within 1.6e-3 mm of one axis. 1520's test (a thousandth) did not see the
  ball as staying put; seen as staying put, the centres seen from the two
  contacts lie up to 1.4e-3 mm apart, which the walk's tolerance (1e-4)
  refused. Port patch 1523 takes a support for a tube of the ball's radius
  where the centres seen from its section's points up to half the radius
  away lie within 5e-3 mm (at most R / 200) of the contact's, and accepts
  such a ball's sections with their centres within that tolerance; exact
  tubes and every other walk are as before.

On the stored body before the item both rims round, valid, with the stored
body's 24 faces after it, within 2.1e-4 mm of it both ways, the volume
0.0083 mm³ below the stored body's; on the replay's body likewise (24 / 24
faces, within 2.5e-4 mm, 0.0054 mm³ below).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `6f05020f` 8 Fillet2 | 1 / 1 parametric, verified, edges read by their names; builds on the stored body before it too | |
| `6f05020f` final Body1 | 47 / 47 faces; volume 2.6e-8 relative from the file's | |

The design imported alone (release build, OCCT with the port's patches
through 1523): 12 / 0 / 0 / 0 of 12 (parametric / partial / fallback /
skipped), as before. Test: `geometry.fillet_stationary_ball` (each corner
one face; the case `lid-rim-stationary-ball` with the replay's body and,
where the case has it, `stored-before.brep`, the stored body before the
item, each with the stored body's faces after it).

## A wall's edges rounded past a concave corner into a tip (mitcad#1425)

`5d6ee474` item 88 (Fillet45, radius 5, six edges in two chains), with
the same item in `36f79fb9` and `81beaf7b` (copies of the design) and in
`9cef13ca` (which refers to `36f79fb9`'s design and imports it with it).
Found among the rounding specs of mitcad#1398 ([rounding-specs.md](rounding-specs.md),
`T88-24` to `T88-29`); the input is the stored body of the history's state
58 (the spec's input and its stored state before agree exactly), so the
cause is in OCCT. Traced with OCCT's fillet alone (TKFillet built from the
port with probes) on that body.

- **The file's construction.** A bar's front wall runs from a boss, which
  it meets through a concave rounding of 3 (a torus), to a concave corner
  rounded with 3 (a cylinder about the vertical) that turns it into the
  side of the hook's tip. The tip's top and bottom edges are rounded with
  4; that rounding goes on round the corner up to the wall as a corner
  patch (a B-spline tangent to the wall, the corner's cylinder and the
  tip's rounding). The bar's top and bottom slope by 2.2 degrees to the
  tip's and meet them along creases. Each chain runs along the torus's
  edge with the bar's top (or bottom), the wall's edge and the corner
  patch's edge up to the crease. At the boss the rounding vanishes where
  the torus comes tangent to the top (a face with a degenerated edge). At
  the crease the stored body has one face from the end of the wall: the
  ball rolling between the corner's cylinder and the bar's top plane,
  both continued past their faces (each section's centre 8 from the
  cylinder's axis and 5 under the plane within 0.001 mm), cut by the
  tip's top beyond the crease, the corner patch (a sliver of 0.36 mm² of
  it is left), the tip's rounding of 4 and the tip's side.
- **First deviation.** OCCT's walk was the file's up to the end of the
  wall and round the cylinder (its contacts within 0.0003 mm of the
  file's edges). The contact on the top crosses the crease 0.7 before the
  chain's end vertex, and the walk ran it on over the top's plane (OCCT's
  own end handling). The contact on the cylinder reaches the cylinder's
  edge with the tip's side 3 past the vertex; there the walk went on along
  the tip's side (a face that goes on from the cylinder), the other
  contact standing on the crease, and the corner at the vertex walked the
  cylinder's boundary for the vertex, which it does not hold: "the walk
  round the vertex along the faces at the end does not come back to the
  rounding". With that fixed, the cut on the tip's rounding of 4 took the
  way round its loop with the blend outside the face (0.27 mm off).
- **Port patches 1580 and 1581**
  (`third_party/vcpkg-ports/docs/fillet-run-on-past-the-end-1580.md`): a
  contact that has run off the spine's faces and leaves its face past the
  spine's end, after the other contact left its face into a face at the
  end, ends on its edge, and the blend is walked on over both faces'
  surfaces; the faces at the end are found round the vertex from the first
  face along the way that holds it; an end's cut whose middle lies outside
  its face is computed again on the face's own domain.

On the stored body before the item, both chains: valid and closed, the
stored body's 127 faces; about each end the result on the stored body and
the stored body on it within 0.0007 mm, along each chain within 0.0036 mm
(the torus's vanishing ends, fitted in the file); the change of volume
-200.2687 against the file's -200.2866 mm³ (OCCT's volume, 9e-5); through
the dressup (`mitcad-rounding-specs`, `T88-24`) NEAR, 5.6e-6 from the
file's change. `T88-29`, a later candidate (nine edges, found against the
history's state 59), still fails in the walk; the import takes `T88-24`.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `5d6ee474` 88 Fillet45 | 1 / 1 parametric, verified, edges read by their names in the file (1580, 1581); new faces within 0.0036 mm of the file's (target 0.01) | |
| `36f79fb9` 88 Fillet45 | 1 / 1 parametric, verified, read; the same | |
| `81beaf7b` 88 Fillet45 | 1 / 1 parametric, verified, read; the same | |
| `9cef13ca` (the referred design's item 88) | 1 / 1 built: the import of `9cef13ca` dumps no failed definition of item 88 any more (six before) | |
| `5d6ee474`, `36f79fb9`, `81beaf7b` Body2 | 128 / 128 faces; volume 4.7e-8 relative below the file's (2.0e-9 while item 88 held the stored body) | |

The designs imported alone (release build, OCCT with the port's patches
through 1560, 1580 and 1581): `5d6ee474`, `36f79fb9`, `81beaf7b` each 61 /
0 / 3 / 3 of 67 features (parametric / partial / fallback / skipped, 60 /
0 / 4 / 3 before), 57 verified (56), inputs 60 read and 1 inferred; their
26 sketches, components and other items as before; `9cef13ca` as before
(20 / 0 / 0 / 1 of 21). Test: `geometry.fillet_torus_side_ends` (the case
`fillet-torus-side-ends`, the stored bodies before and after the item;
fails without 1580 and without 1581). No synthetic body: the corner patch
is the end of an earlier rounding that fades into the wall tangentially,
which OCCT's own fillet does not make.

## A cut face's outline rounded past a tube's rims tighter than the ball (mitcad#1426)

`6eccefc2` item 11 and `c23a90e7` item 12 (Fillet7, radius 1.5, two
chains of eight edges), found among the rounding specs of mitcad#1398
([rounding-specs.md](rounding-specs.md), `T11-4` to `T11-16`, `T12-0` to
`T12-10`). The rounding's computation failed on the replay's bodies and
on the stored bodies alike (the class "an exception in a rounding's
computation" of [f3d-rounds-2.md](f3d-rounds-2.md), the rational
sections' weights), so the cause is in OCCT. Traced with OCCT's fillet
alone (TKFillet built from the port with probes) on the specs' bodies.

- **The file's construction.** A tube (bore 25, outside 30, 30 long; the
  second design's 20 and 25) is cut by the plane y = -10; its four rims
  are rounded with 1 (tori). The item rounds the outline of each cut face
  with 1.5: the face's lines on the two end planes, the outside and the
  bore, and its arcs on the rims' tori, one tangent chain. At the bore's
  rims (the bore's edge with the cut face acute) the stored body ends the
  roundings along the end plane and along the bore where their axes cross
  and closes the corner with a vertex blend (a cubic B-spline, 2.435 mm²)
  and a torus about the bore's rounding's axis (major radius 0.5, minor
  1, 0.583 mm²): the construction of port patch 0970, the bore in the
  place of a leaning wall. At the outside's rims (the edge obtuse) the
  ball touching the cut face, the end plane and the outside lies clear of
  the rim; the end plane's rounding runs on past the corner to the rim's
  meridian through its contact, the outside's down to 1.0228 above the
  end plane, and a strip (0.524 mm²) and a triangle (1.619 mm²) close the
  corner: every point of them is 1 from a centre 0.5 from the end plane's
  rounding's axis and 1 inside the outside (the strip) or 0.5 from the
  outside's rounding's axis (the triangle), the rim's own ball rolled on
  between the outside and the end plane's rounding, then between the two
  roundings, down to where their contacts on the cut face meet.
- **First deviation.** No ball of 1.5 rolls round a rim of 1: OCCT walked
  the chain over the torus and the approximation of the walk threw. Patch
  0970 splits a chain at such a corner only where the corner is a
  cylinder between two planes and the other wall's edge is square or
  acute.
- **Port patch 1590**
  (`third_party/vcpkg-ports/docs/fillet-tight-rim-corner-1590.md`): the
  chain is split at a rim's torus as at 0970's corner; where the other
  wall's edge with the face is acute (or square), 0970's vertex blend and
  torus close the corner with that wall a cylinder; where it is obtuse,
  the ends walk on past their vertex, are not cut by the face at the end,
  and patch 1380's strip and triangle (the rim's own ball, here inside
  the material) close it.

On the stored body before the item: valid, the stored body's 73 faces,
about the outlines the result on the stored body and the stored body on
it within 0.0057 mm (the vertex blends; the strips, triangles and tori
within 0.0004 mm), the material taken 83.349390 against the file's
83.349888 mm³; through the dressup (`mitcad-rounding-specs`, `T11-15`)
NEAR, 6.0e-6 from the file's change. On the replay's body of `c23a90e7`
(`T12-0`): NEAR, 1.7e-4.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `6eccefc2` 11 Fillet7 | 1 / 1 parametric, verified, edges read by their names in the file (1590); new faces within 0.0057 mm of the file's (target 0.01) | |
| `c23a90e7` 12 Fillet7 | 1 / 1 parametric, verified, read; the same | |
| `c23a90e7` Body1 | 82 / 82 faces; volume 7.2e-7 relative above the file's (equal while item 12 held the stored body) | |
| `6eccefc2` Body1 | 69 / 73 faces; volume 1.8e-5 relative below the file's, 0.26 mm off (equal while item 11 held the stored body) | item 8 (Fillet3, radius 1.5, parametric and verified) builds four corners of the other tube's ends without the file's horn tori (major and minor radius 1.5; its check: 4 of the file's new faces up to 0.112 mm off); the replay's body before item 11 has 45 faces against the stored 49, and item 11's own faces are the file's within 0.0004 mm |

The designs imported alone (release build, OCCT built from the port with
its patches through 1590): `6eccefc2` 8 / 0 / 0 / 1 of 9 features
(parametric / partial / fallback / skipped, 7 / 0 / 1 / 1 before), 8
verified (7), inputs 7 read and 1 inferred; `c23a90e7` 9 / 0 / 0 / 1 of 10
(8 / 0 / 1 / 1 before), 9 verified (8), 8 read and 1 inferred; both
designs' 3 sketches as before. Test: `geometry.fillet_tight_rim_corner`
(the tube of the case, a block with an obtuse front wall, and the case
`tube-rim-tight-corners`: the stored bodies before and after the item;
fails without 1590).
## An opening's wall rounded through the corners of earlier roundings (mitcad#1427)

`c4e070f9` item 8 (Fillet2, radius 0.2), found among the rounding specs of
mitcad#1398 ([rounding-specs.md](rounding-specs.md), `T8-0` to `T8-7`).
The replay's body before the item lies within 1.6e-7 mm of the history's
stored state 6 about the item, so the cause is in OCCT. Traced with OCCT's
fillet alone (TKFillet built from the port with probes) on that body.

- **The file's construction.** A plate 10 thick (the base body) whose top
  and bottom rims are rounded with 0.2: along a side P, cylinders that go
  on into tori along arcs, and along a cylinder of 5, tori of 4.8 / 0.2. A
  later extrusion (Extrude2) adds a face X, an extrusion of such a torus's
  section tangent to the top, next to the side's rounding; then an
  opening (Extrude3) cuts the plate with a plane wall W that meets the
  top, the bottom, the cylinder of 5 (a convex crease of 28 degrees), the
  side P (a crease of 3.5 degrees) and the roundings and X between them.
  Item 8 rounds W's whole edge loop (twelve edges) with 0.2. The stored
  body after it: along the top and the bottom one cylinder each between
  W and the plate's face, vertical cylinders along the cylinder of 5 and
  along P, and at each of the four corners a piece of a sphere of 0.2
  whose centre lies R from W and the two faces it meets there, on the
  earlier rounding's centre line (the torus's centre circle on the
  cylinder's side, the side's rounding's axis on P's side): the ball of
  0.2 stays put in the earlier rounding's tube there. On P's side the
  rounding along the top runs straight on, past where W's edge with the
  top ends, to that ball; X, the torus's part at the corner and the edges
  between lie under the ball and are gone. 169 faces; the change of
  volume -0.052871 mm³ against the input.
- **First deviation.** W's boundary turns where its edge with X meets its
  edge with the torus (X and the torus meet at a crease), at the top and
  at the bottom: OCCT makes two contours, A (X, the top, the cylinder's
  side, the bottom, the bottom's X) and B (the bottom's torus and
  rounding, P, the top's rounding and torus). B's walk is the file's: the
  vertical cylinder along P, the ball staying put over the side's rounding
  (a piece of the sphere). A's ball rolls on the top and W (its contact
  passes over X onto the top) up to a section 0.165 mm short of the
  ball's centre, and the corner at each of the two vertices
  (PerformTwoCorner) failed: "BRep_Tool:: no parameters on surface" (the
  spec's "an edge at the vertex has no curve on a face the corner takes it
  on"; the first candidate, `T8-0`, A's seven edges alone, "the corner's
  computation gives no result" at the same vertices). Beyond that, on the
  cylinder's side A's walk over W's edge with the top's torus stopped where
  its contact on W reached the vertical piece's first point (1301), with
  the ball's quarter turn round the torus's section still to go: that part
  of the ball was missing, and the build of the result failed on the gap.
- **Port patches 1600 and 1601**
  (`third_party/vcpkg-ports/docs/fillet-still-ball-corners-1600.md`): a
  walk ends at the next analytic piece only where its other contact lies
  within a tenth of that piece's section too; two stripes of one radius at
  a vertex, one with a section on the other's cylinder run on, past which
  its spine runs between W and tubes of the radius about curves through
  that section's centre, meet there: the cylinder run on, the pieces past
  it dropped, the points and the section's edge shared.

On the replay's body before the item, W's twelve edges: valid and closed;
every new face within 8e-6 mm of the stored body after the item, its faces
within 7e-6 mm of the result (about the opening both ways within 1.2e-5
mm); the change of volume about the opening -0.053109 against the file's
-0.053108 mm³ (of the whole body -0.053063 against -0.052871, the
difference the replay's own outside the item: faces of other features 1e-4
to 2.7e-4 mm off the stored body's). Through the dressup
(`mitcad-rounding-specs`): `T8-1` (four edges found against the history's
state 7, whose chains take the loop) and `T8-6` (the loop's twelve edges)
build the stored body's 169 faces, the change 1.1e-3 from the file's
(OFF only by that difference of the input); `T8-0` (the seven edges named
in the file: A alone, whose chain OCCT ends at the two vertices) and
`T8-7` (fourteen edges, X's creases with the tori among them) still fail.
The import takes `T8-1`.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `c4e070f9` 8 Fillet2 | 1 / 1 parametric, verified (1600, 1601); new faces within 1.2e-5 mm of the file's (target 0.01) | the edges inferred (the history's state 7), not read: the seven edges the file names stop at the two vertices where W's boundary turns, while the file's rounding takes the whole loop |
| `c4e070f9` Body1 | 170 / 170 faces; volume 2.0e-8 relative above the file's (4.5e-16 while item 8 held the stored body) | |

The design imported alone (release build, OCCT with the port's patches
through 1581, 1600 and 1601): features parametric 12 / 12 (11 before, item
8 fell back), verified 8 / 8 (7), inputs 9 read and 1 inferred (item 8),
sketches 2 / 2 parametric, the body exact. Test:
`geometry.fillet_still_ball_corners`: a D-shaped block whose wall's edges
are rounded through its top rim's torus (synthetic, 1600; it threw or made
an invalid body without), and the case `fillet-opening-still-corners`, the
replay's body before the item and the stored body after it (fails without
1600 and without 1601). No synthetic body for 1601: the turn of W's
boundary comes from a later feature's face over the end of an earlier
rounding.
## A groove's rim rounded past a corner of the ball's radius (mitcad#1428)

`09c282ac` item 22 (Fillet13, radius 0.5, twelve edges in four chains).
Found among the rounding specs of mitcad#1398 ([rounding-specs.md](rounding-specs.md),
`T22-0` to `T22-5`, "the rounding's surface twists"); the input is the
replay's body before the item, which lies on the history's stored body of
state 16 within 1e-6 mm about the item (four earlier roundings far from it
differ by up to 3.1e-4 mm). Traced with OCCT's fillet alone (TKFillet built
from the port with probes) on the input and on the stored body.

- **The file's construction.** Two legs, each a profile extruded along z: a
  flange whose top y = 5 meets a slanted side through a convex corner
  rounded with 0.5, the slanted side meeting the leg's side x = 3 (x = 17
  on the other leg) through a convex corner rounded with 2, and above the
  flange a wall x = 0 (x = 20). A groove, a concave cylinder of 12.5 along
  x, is cut across both legs. The item rounds the groove's edges with the
  wall, the side, the slanted sides and the roundings of 2 with 0.5; the
  flange's top and its corner rounding join the chain as tangent edges (the
  edge with a chamfer of the flange at the far end does not). In the
  stored body after the item, every new face lies on the rolling ball's
  envelope (its centre 13 from the groove's axis): a torus along each
  wall's arc and along each side, a cylinder along the flange's top, a
  piece of the ball's sphere (0.676 mm2) where the chain runs over the
  corner rounded with 0.5 (the ball's centre stays on that corner's axis
  while its contact sweeps round it), B-splines over the slanted sides and
  the roundings of 2. Where the wall's arc meets the flange's top, the
  cylinder runs on to x = 0.5 and it and the wall's torus are cut along
  their intersection. The item removes 7.23 mm3 (16 new faces, 156 in all).
- **First deviation.** OCCT's sphere piece (port patch 0670) went from the
  corner's start to spine parameter 11.66, far down the chain round the
  rounding of 2, instead of 3.86: the section where the walk goes on from
  the ball was taken as the last root of the contacts' mid-point's distance
  from the guide's normal plane, and the guide, turning round the rounding
  of 2, swings its normal plane back through the ball there. The walk over
  the slanted side started from that section against the guide: "twisted".
  With one chain only (the specs `T22-1` to `T22-4`) the same walk failed
  in the other legs' chains or left them out (0.89 mm3 removed). With that
  fixed, the corner at the wall was filled with a plate 0.049 mm off the
  roundings: `PerformTwoCornerbyInter` cut the cylinder by the wall from the
  point where the torus's contact on the wall crosses it, found on the
  contact's circle at parameter -0.069, and looked for it again on the
  circle's p-curve cut to [0, 2 pi].
- **Port patches 1610 and 1611**
  (`third_party/vcpkg-ports/docs/fillet-groove-rim-corners-1610.md`): the
  walk goes on from a standing ball's sphere only at a section where the
  guide's normal planes pass the ball forwards; the crossing roundings' cut
  takes a periodic p-curve over the parameters about the crossing.

On the stored body before the item: valid and closed, the stored body's
156 faces, every new face on the ball's envelope within 1e-5 mm, the
result on the stored body and the stored body on it within 0.0013 mm.
The stored body's faces over the roundings of 2 are approximations (the
ball's centre seen from them up to 0.0006 mm off the envelope, their edges
with the roundings of 2 with p-curves 0.0013 mm off their curves): the
distance between the result's new faces and the file's, integrated over
them, is 0.0020 mm3 (2.8e-4 of the item's change, the result keeping that
much more); the volume integrals of the stored body are off by about 0.01
mm3 at those edges, so the change of volume measured by the bodies'
volumes (`mitcad-rounding-specs`, `T22-0`: 1.9e-3, OFF) does not tell it.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `09c282ac` 22 Fillet13 | 1 / 1 parametric, verified (1610, 1611); new faces within 0.0013 mm of the file's (target 0.01); the change of volume within 2.8e-4 of the file's by the faces (target 1e-4) | the volume: the file's own approximation of the faces over the roundings of 2 (up to 0.0013 mm off the exact rounding, which the result follows within 1e-5 mm) |
| `09c282ac` 22 inputs | 0 / 1 read, 1 inferred (the edges the history's state 17 takes away, the file's twelve) | the file names leg 2's edge with its rounding of 2 as two edges, split where that cylinder's seam crosses it; the replay's cylinder has its seam elsewhere and one edge there, and the lookup by name takes a file edge made of replay edges but not one that is part of a replay edge (follow-up) |
| `09c282ac` Body1 | 180 / 180 faces; volume 1.7e-6 relative below the file's (0.0145 mm3; 8e-16 while item 22 held the stored body) | the item's result keeps the exact rounding where the file's approximates it (above) |

The design imported alone (release build, OCCT with the port's patches
through 1581, 1610 and 1611): 25 / 0 / 0 / 1 of 26 items (parametric /
partial / fallback / skipped; 24 / 0 / 1 / 1 before; the skipped item is
suppressed in the file), every built feature verified, the history's
states matched 19 of 20 (18), inputs read 17 / 19 of the built features
(item 22 and, as before, Extrude5 inferred); its 6 sketches as before. Test:
`geometry.fillet_groove_rim_corners` (a synthetic leg, and the case
`groove-rim-corners`, the stored bodies before and after the item; fails
without 1610 and without 1611).

## A tube's rims rounded up to where its outside is cut at a crease (mitcad#1434)

`6eccefc2` item 8 (Fillet3, radius 1.5, four edges), the follow-up of
mitcad#1426: parametric and verified, but its check flagged four of the
file's new faces up to 0.112 mm off, and since item 11 became parametric
(mitcad#1426) the final body had 69 of the file's 73 faces, 0.26 mm off.
Traced with OCCT's fillet alone (TKFillet built from the port with
probes) on the replay's body before the item, which lies on the history's
stored state 4 within 2.3e-6 mm.

- **The file's construction.** Two tubes joined: one along x (outside 30
  about the line y = 52, z = 15, end planes x = -15 and 15) whose outside
  is cut by the plane y = 26.0511 where it meets the other tube; the cut
  face is a strip there along each line L where it meets the outside
  (z = -0.0551 and 30.0551), at a convex crease of 30.1 degrees. The item
  rounds the outside's rims on the end planes with 1.5: four arcs, each
  ending at a vertex V of L on an end plane. The stored body after the
  item ends each rim's torus at V's section and closes the corner with a
  horn torus about L (major and minor radius 1.5, 1.342181 mm²) through
  P, the torus's contact on L, 1.5 from V: the ball rolled on over L while
  touching the end plane, its centre turning about L by 59.9 degrees until
  it lies in the cut face's plane; the cut face's corner at V is cut along
  the ball's circle there (0.482854 mm² less each, R² (1 - pi / 4)).
- **First deviation.** Item 8 itself: OCCT ran the rim's torus on past V
  and cut it by the cut face's plane, from P to the end plane's edge with
  the cut face; that cut runs into the other tube's material beyond the
  strip. With OCCT alone the result was invalid (25 faces against the
  file's 29, the file's horn tori 0.167 mm from it); the import's dressup
  repaired it to a valid body of 25 faces with the tori cut that way (the
  check's four faces up to 0.112 mm off), and items 9 to 11 built on it.
  The same design's other tube has its rims rounded with 1 by item 3 up to
  the same kind of vertex at a crease of 70.5 degrees, where the cut stays
  on the cut face: there the stored body has the torus cut by that face,
  as OCCT makes it.
- **Port patch 1620**
  (`third_party/vcpkg-ports/docs/fillet-crease-end-corner-1620.md`): port
  patch 1220's ball turning about a crease at the end also at the crease's
  own end vertex, where the face at the end is a plane through the crease
  and its cut of the analytic end piece run on past the section would
  leave it: the piece is cut back to the section and the ball turns on to
  the face's plane.

On the stored body before the item: valid, the file's 29 faces, every
face of the result on the stored body after the item and every face of it
on the result within 1e-6 mm, the material taken 80.030374 against the
file's 80.030203 mm³; before, invalid with 25 faces.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `6eccefc2` 8 Fillet3 | 1 / 1 parametric, verified, edges read by their names in the file; new faces within 1e-6 mm of the file's (target 0.01); the check flags nothing (before: 4 faces up to 0.112 mm off) | |
| `6eccefc2` body before item 11 | 49 / 49 faces (45 before) | |
| `6eccefc2` Body1 | 73 / 73 faces (69 before); volume 8.9e-8 relative above the file's (1.8e-5 below before) | |
| `c23a90e7` Body1 | 82 / 82 faces, volume 7.2e-7 relative above the file's, as before | |

The designs imported alone (release build, OCCT from the port with its
patches through 1601 and 1620): `6eccefc2` 8 / 0 / 0 / 1 of 9 features
(parametric / partial / fallback / skipped, as before), 8 verified, inputs
7 read and 1 inferred (item 3's edges), sketches 3 / 3; `c23a90e7` 9 / 0
/ 0 / 1 of 10, 9 verified, 8 read and 1 inferred, as before. Test:
`geometry.fillet_crease_end_corner` (a cut cylinder whose cut face is a
strip at the corners, and without the strip; the case
`tube-end-crease-corners`: the stored bodies before and after the item;
fails without 1620).

## A groove's rim read where the file splits an edge at a seam (mitcad#1437)

`09c282ac` item 22 (Fillet13, radius 0.5) is parametric and verified since
mitcad#1428, but its edges came from the history's state 17, not from the
file's names: the import's lookup by name failed on leg 2's edges with its
rounding of 2.

- **The file's edges.** The item names 18 edges. Leg 2's edge with its
  rounding of 2, at each end of the groove, is two edges in the file,
  split where that cylinder's seam crosses it (1.082 and 4.461 mm long);
  the replay's cylinder has its seam elsewhere, and one edge there
  (5.543 mm). Each pair's two inputs have the same names (the groove, the
  cylinder and a face at one end), and the two pieces of each length, one
  at each end of the groove, are mirror images.
- **First deviation: the decoder.** Of the edges between the two faces
  the names give, the decoder kept those that start at the face the recipe
  lists first at an end (`NamedState::edges_fitting`); the mirror image
  runs the other way, so each pair's names fitted the piece at one end
  only, and both inputs of the pair took it: one input 21.7 mm, the other
  22.1 mm off the curve it stores (the file's own copy of the edge as the
  input saw it, mitcad#306), while the piece that is that curve's stored
  edge lay between the same two faces. The stored curve was consulted only
  where the names fitted several edges.
- **Then the lookup.** With the four pieces read, none is a replay edge or
  made of replay edges: the lookup by name
  (`dressup_edge_match_within`, `core/import-replay/src/refs.rs`) found
  a file edge made of several replay edges, not a file edge that is part
  of one.
- **Fix.** The decoder (`off_the_names_by_curve`,
  `core/f3d-design/src/inputs.rs`): where no edge the names fit lies on
  the input's stored curve, the edge between the same two faces that is
  that curve's stored edge (else the one piece of it) is the input's. The
  import (`dressup_edge_parts`, `refs.rs`): the inputs of a set the replay
  lacks are looked for together; a replay edge whose ends two or more of
  them join end to end, whose length theirs add up to (within 1e-3 of it or
  the tolerance) and whose middle lies on one of them is taken once for all
  of them (the ends within 1e-3 mm, else within the geometric tolerance,
  noted). A part that fits two edges of one body, or an edge two sets of
  parts fit, is left out; the same edge in two bodies keeps the first, as a
  choice.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `09c282ac` 22 Fillet13 inputs | 1 / 1 read (inferred before) | |
| `09c282ac` 22 Fillet13 | 1 / 1 parametric, verified (its state 17 within 1.4e-6, as before) | |
| `09c282ac` inputs read | 18 / 19 (17 before) | Extrude5 inferred, as before |

The design imported alone (release build): items as before (25 / 0 / 0 / 1
of 26 parametric / partial / fallback / skipped), the history's states
matched 19 of 20 as before. Tests: `refs::dressup_tests::a_file_edge_split_where_the_replays_is_not_is_part_of_it`
(a quarter circle the file splits at 20 degrees: neither part alone, both
together in either order, not with a gap, not one part, not an edge with
the same ends whose middle is elsewhere, the first body of two copies as a
choice, neither of two edges of one body) and
`inputs::tests::an_edge_its_end_faces_miss_is_found_by_its_stored_curve`
(the decoder: the edge between the faces that is the curve's, the names'
edge where it lies on the curve, the names alone where no edge does).

## An opening's wall read by its named edges, the chain run on through the turn (mitcad#1435)

`c4e070f9` item 8 (Fillet2, radius 0.2, the opening's wall, mitcad#1427)
is parametric and verified since port patches 1600 and 1601, but its edges
came from the history's state 7 (`T8-1`): the file names seven of the
wall's twelve edges (`T8-0`), contour A of mitcad#1427 (X, the top, the
cylinder of 5, the bottom and the bottom's X), and their rounding failed at
the two vertices where the wall's boundary turns.

- **The turn.** At each such vertex V the wall W's edge with X meets its
  edge with the torus of the side's rim rounding at 0.95 rad (54 degrees),
  and the crease between X and the torus runs from V up to the top, where X
  and the torus are both tangent to the top: the angle between their
  normals is 0.56 rad at V and 0 at the crease's other end
  (`mitcad-rounding-specs --chains`, which prints the edges a chain adds and
  the edges at its ends and turns with their faces' angles). The dressup's
  own tangent chain (`detail::follow_tangent_chains`,
  `geometry/src/face_select.cpp`, mitcad#224) runs on only where edges
  meet within 0.01 rad, so the seven edges stayed seven, and OCCT's corner
  at V had nothing to end against. The file's rounding takes the whole
  loop of twelve (its stored body after the item).
- **Fix.** The chain also runs on, at a vertex, into a sharp edge of the
  same convexity that lies on a face the edge lies on, where their other
  faces meet there along a crease that fades out: tangent at its other end
  (within the smooth-edge angle, 1e-3 rad). Around the crease the two other
  faces are one smooth surface, and the edges along them run on into each
  other. Where the crease stays one along its length the chain stops as
  before: in another design of the comparison below, edges meeting at 1.06
  to 1.18 rad between faces creased 0.73 to 0.81 rad along their whole
  edge, which a first form of the rule (the other faces joined through any
  smooth faces) took into the chain and so changed that design's item.

Through the dressup (`mitcad-rounding-specs`): `T8-0` (the seven named
edges) now builds the stored body's 169 faces, the change of volume 1.1e-3
from the file's (OFF, as `T8-1` and `T8-6`: the difference of the replay's
input, mitcad#1427); `T8-2` (one edge) builds the same; `T8-7` (fourteen
edges, X's creases with the tori among them) still fails, as before.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `c4e070f9` 8 Fillet2 inputs | 1 / 1 read (inferred from state 7 before) | |
| `c4e070f9` 8 Fillet2 | 1 / 1 parametric, verified (its state 7 within 1.3e-7) | |
| `c4e070f9` inputs read | 10 / 10 (9 before) | |

The design imported alone (release build): features parametric 12 / 12,
verified as before. Test: `geometry.suite.tangent_chain`
(`test_chain_runs_on_across_a_fading_crease`: a bar bent 30 degrees at a
mitre, its top edge rounded; the bottom's edges with the two roundings are
one chain where the roundings are tangent to the top, and the fillet and
chamfer take both; where the top cuts the roundings off, the crease stays
and the chain stops at the turn).

Both items, the five other designs of the comparison (`0f55ca9e`,
`648b0272`, `76421ee5`, `852ad5eb`, `7e0036a0`: designs of the specs'
index with fillets of four or more edges whose inputs are read), imported
alone before and after: every item's outcome, inputs and history match the
same (the same deviations), apart from the two items above.

## Linked curves after a sweep the replay unites exactly (mitcad#2921)

`db73863f`'s nut: since mitcad#2879 the sweep along its thread (item 9) is
the replay's own exact union of its turns, its faces up to 8.3 µm off the
stored ones, and the items after it are checked carrying that difference
on. The sketch on the nut's top (Sketch9, item 18) has 12 linked curves:
the outline the sweep leaves on the top face (nine splines and a line),
an arc of the nut's rim and a circle. With the stored bodies under it 11
of them were projections; on the replay's bodies 1.

A linked line, circle, arc or ellipse that no edge projects onto within
the snap's 2 µm is now looked for again within the import's geometric
tolerance (`snap.rs`: the projection rule's candidates and the snap's
options, the edges within 2 µm first; the move is noted as the item's
deviation). On this design the second pass finds the line's edge (8.2 µm
off), and the run's traces name the rest:

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| Sketch9 linked curves as projections | 1 / 12 | see below |
| Sketch9 on the right plane | 1 / 1 | |
| Extrude6 (item 19) parametric without a base feature after it | 0 / 1 | see below |
| design features parametric | 136 / 137 | Extrude3 (item 93), mitcad#2739 |

- The eight splines between the rim and the line (the outline's pieces):
  the replay's top face is bounded by other edges than the stored one. The
  replay's sweep splits its side faces in other places (one replay edge
  runs along four of the file's splines, another along two), so each of
  them lies on a part of a replay edge, and a projection follows whole
  edges or whole edges end to end (`Projection` in `core/sketch/src/lib.rs`:
  `source` and `chain`). They stay fixed reference geometry. Needed: the
  sweep's side faces split where the file's are, or a projection of a part
  of an edge.
- The ninth spline follows one replay edge (5.8 µm off) and the line one
  (8.2 µm off), but moving them alone opens the outline where the splines
  that stay meet them (the region the extrusion after the sketch names
  would change): both stay.
- The rim's arc and the line: the arc was put on the edge of the sketch's
  face (within 1e-5 mm), with the corner it shares with the line where the
  face's edges meet; the replay's edges end 0.3 to 0.47 µm from there, so
  the snap leaves both (a placed point moves no further) and neither is
  exactly where its edge projects.

Extrude6 (item 19) joins the region between the rim and the outline to
the nut. Its result's new faces lie on the file's within 0.01 mm but one:
a 5.23 mm² piece of a wall of the nut before the item, from the sketch's
plane to the extrusion's top (x 12.64 to 13.69, y 19.10 to 20.69,
z 40.78 to 43.19 mm), 1.26 mm from the file's result at its top, next to
the corner where two of the outline's splines meet. At that point the
replay's body before the item and the file's state before it both have the
wall (0 and 1e-4 mm off): the difference is not an earlier item's. The
file's join buries that wall and the replay's leaves it. What differs
between the two joins is the profile against the walls it follows: the
splines are at the file's numbers, the walls are the replay's, up to
8.3 µm away (on the stored body the same join is exact). A base feature
brings the nut to the file's state after the item, as before this round.
Not settled: whether putting the splines on the parts of the replay's
edges they follow (fixed reference geometry on the replay's walls, as the
snap does for lines and arcs) makes the join bury the wall; the next probe
is that move, then the item's check.

### Second round: projections of a part of an edge

A projection may now follow a part of its edge's curve, or of a chain's
joined curve (`Projection::part`, fractions of the curve's parameter
range; [reference/sketch-projections.md](../../model-api/src/reference/sketch-projections.md), *Projections of a
part of an edge*). The import looks for a linked line or spline that no
edges follow whole on a part of one edge, or of edges end to end whose
first starts before it or whose last ends past it (`linked.rs`,
`partial_chain`), and a spline on a part of an arc becomes that arc
(the replay makes the sides that straight profile edges along the sweep's
axis sweep exact cylinders; the file's are splines). On this design every
one of the outline's ten curves is found, each 5.8 to 8.24 µm off its
replay edge:

| Linked curve | Replay edge(s) | Part |
|---|---|---|
| the line | one whole edge (the sweep's start face) | whole |
| spline 1 | two edges of one side face, the first whole | 0 to 0.546 of the two joined |
| splines 2, 3, 4 | one edge of that side face | 0.091–0.441, 0.441–0.777, 0.777–1 |
| splines 5, 6 | one arc edge (an exact cylinder) | 0–0.6, 0.6–1, both arcs now |
| splines 7, 8 | one arc edge (another cylinder) | 0.365–0.9999, 0.0001–0.365, both arcs |
| spline 9 | one whole edge | whole |

Put there all at once, the outline no longer closes: the replay's edges
do not meet at the outline's corners as the file's curves do (the
sketch's curves meet only within 1e-5 mm, `RESOLUTION` in
`core/sketch/src/regions.rs`, the gap a profile's faces heal):

| Corner | Gap on the replay's edges | Kind |
|---|---|---|
| spline 1 / spline 7 | 0.54 µm | along the arc: the arc's part ends where the file's corner is nearest, not where the replay's neighbouring edge ends (about 1e-6 mm off the circle) |
| spline 8 / spline 9 | 0.39 µm | the same |
| spline 9 / the rim's arc | 0.46 µm | along the rim: the rim's arc, kept on the sketch face's edge, is no chain candidate (an arc) |
| the line / spline 6 | 0.22 µm | along the arc past its edge's end (the line's end lies on the circle within 1e-7 mm) |
| spline 5 / spline 4 | 2.0e-5 mm | across: the side face's edge (a B-spline from the plane's cut through the swept spline face) ends 2.0e-5 mm outside the exact cylinder of the arc beside it (radius 21.12473 against 21.12475) |

The first four are where the parts end, not the replay's geometry: a
part end inside an edge, or an arc's or line's end, placed where the
neighbouring replay edge ends would close them to about 1e-6 mm (not
done). The fifth is the replay's sweep (mitcad#2836: the B-spline sides
fitted on their own, the cylinders exact, fused with a fuzzy value of
1e-5 mm): its edges there end 2.0e-5 mm apart, twice what a sketch
joins. So the curves stay fixed reference geometry (Sketch9 linked
curves as projections 1/12) and Extrude6's profile stays at the file's
numbers, 8.3 µm off the walls it follows: its join still leaves the wall
the file's buries, and a base feature brings the nut to the file's state
after it. Needed: the sweep's spline sides meeting its cylinders within
1e-5 mm (mitcad#2836's construction), and the part ends placed where the
replay's neighbouring edges end.

### Third round: the outline's corners closed on the replay's edges

Three changes close the outline (`linked.rs`):

- The corners. Where two linked curves found on the replay's edges meet
  at a corner of the file's sketch but their parts end apart, each end
  moves along its curve to where the two cross (`close_corners`): a
  part's end inside an edge, or a line's or an arc's end past its edge's
  end along the same line or circle (a projection's part may now reach
  past a line's or a conic's ends, `project::curve_part`), a B-spline's
  only within it. On this design the four corners of the earlier table
  close to 1e-14 to 1.2e-8 mm; the fifth (spline 4 / spline 5, now
  measured 1.19e-6 mm: the B-spline side edge ends outside the cylinder
  and the two do not cross) is taken as closed, within a fifth of the
  1e-5 mm at which a sketch's curves meet.
- The rim's arc. Linked arcs are looked for on edges too, whole or on a
  part (of a whole circle over its seam too); the rim's arc follows the
  rim's whole edge, its ends where the line and the ninth spline end.
- The region check. The circle of the sketch's own that the file holds
  through the corner of the line and spline 6 now passes through the
  corner where the replay's edges put it (8.2 µm off the file's), as the
  solver makes it, so the curves there still meet. That circle then
  lies on the replay's exact arcs (splines 5 and 6), which in the file
  run up to 6 µm beside it: the sliver region between them is gone and
  the outline's region is bounded by the circle along there, its key
  changed. The move is kept where the regions are the same areas within
  the import's tolerance (`regions_alike`: regions no wider than the
  tolerance left out, the rest pairing by area and centroid).

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| Sketch9 linked curves as projections | 12 / 12 | |
| Sketch9 on the right plane | 1 / 1 | |
| Extrude6 (item 19) read and parametric, no base feature after it | 1 / 1 | |
| design features parametric | 135 / 137 | Extrude3 (item 93), mitcad#2739; Fillet5 (item 137), below |

Extrude6's join on the outline's projections buries the wall the file's
buries: verified, 7.2e-5 off the file's state (4.4e-4 before), and the
base feature after it is gone. The nut's items 20 to 136 now build on the
replay's own body instead of the file's state after item 19, and
Fillet5 (item 137), a rounding of the top edge of a bump the extrusion
before it adds outside the nut's rim, fails there: the rounding is wider
than the bump's top face and cannot meet the bump's inner wall beyond it
(the geometry kernel stops the rounding where it rolls on an edge of a
neighbouring face). On the file's exact state before it (the import with
`--retry-bodies replace`) the same rounding is read and verified, so the
cause is upstream. Not yet measured face by face; the likely place: the
bump's end lies on the rim 16 µm from the corner
where the sweep's wall (spline 9 of Sketch9, the replay's 5.8 µm off the
file's) meets the rim, and the sweep's walls are the replay's, up to
8.3 µm off the file's (item 9, mitcad#2879's exact union). Needed: the
sweep's walls where the file's are (mitcad#2836's construction), or a
retry of an item that fails on bodies within the tolerance on the file's
exact state by default. Before this round the base feature after item 19
hid it.

### The rounding of the bump on the rim, measured face by face (mitcad#3056)

Fillet5 (item 137) rounds with radius 2 the top edges of a bump that the
extrusion before it (item 136) adds outside the nut's rim: a lens between
the nut's cylinder (radius 25) and a cylinder of radius 5.185 bulging
0.54 mm out of it, 5.3 mm long, from the plane 20 mm below up to
z = 41.432. Its top face is 1.856 mm², at most 0.54 mm wide; between
z = 40.919 and 41.432 a strip of the radius-25 cylinder (2.203 mm²)
bounds it inside, where the sweep's groove opens behind it. The file names
four edges, one of them lost in the file (the faces it names are not in
the model where the item was made); the import finds three, one by its
place: the top edge along the outer cylinder and the two bottom edges.

The faces and edges of the bump, compared between the replay's body
before the item and the file's state before it, are the same within
1e-4 mm (areas 1.856066 / 1.856066, 2.202975 / 2.203049, 106.42685 /
106.42689 mm², the edges' lengths within 2e-5 mm). The same three-edge
rounding is read and verified on the file's state (9.6e-6, the import with
`--retry-bodies replace`) and fails on the replay's body: "the rounding
along an edge stops part of the way where it rolls on an edge of a
neighbouring face".

The file's result shows how far the rounding reaches: it takes the top
face away, meets the strip at its top edge (the strip stays, 2.203 mm²),
runs down the outer cylinder to z = 40.60, and at both ends runs past the
bump's ends onto the nut's cylinder (its face from x = -2.92 to 2.94,
down to z = 40.07, the cylinder 5.75 mm² smaller), with four small end
faces there. Within that reach the two bodies differ where the sweep's
groove meets the rim:

| Where | The file's state before the item | The replay's body before it |
|---|---|---|
| the rim beyond the bump's left end | an edge of 0.279 mm to a vertex at x = -2.823, z = 41.090, where the groove's faces part along a level edge (z = 41.09004) | one edge of 26.7 mm on to x = -23.0, the groove's face one piece (z 40.53 to 42.20) |
| the rim beyond the right end | an edge of 9.73 mm to x = 11.79 | an edge of 12.07 mm to x = 13.80 |
| the groove's faces round the bump | four faces (15.40, 3.13, 44.54 and 15.39 mm²) | two faces (44.93 and 154.28 mm²) |

So the first difference is the sweep's (item 9): its walls lie up to
8.3 µm off the file's, within the tolerance, but its faces are split in
other places (the replay's turns are the exact screw motion's pieces,
mitcad#2836; the file's groove has a level edge 0.28 mm past the bump's
end, inside the rounding's reach). The geometry kernel's walk past the
bump's ends then rolls onto another face than on the file's body and
stops. This round did not show which of the two splits the walk needs;
that needs the dressup run on both bodies outside the import (the dump of
`MITCAD_IMPORT_DRESSUPS`, `mitcad-rounding-specs --describe`).

What would make the item read and parametric: the sweep's faces split
where the file's are (a level edge through the groove at the file's height
near the rim), or the rounding's walk carried past the end of a lens-shaped
fin onto the cylinder it stands on whatever the faces beyond are split
into (the dressup or a port patch). A retry on the file's exact state
would bring the nut's body to the stored one before the item and keep the
rounding, but it replaces a body within the tolerance, the nut's
earlier items then no longer shaping it: the import does that only at the
user's choice (`--retry-bodies replace`, mitcad#283), and it is not counted
as a fix here.

| Group (the design, 145 items) | Achieved / target | Cause of the gap |
|---|---|---|
| design features parametric | 135 / 137 | Extrude3 (item 93), mitcad#2739; Fillet5 (item 137), above |
| Extrude6 (item 19) read and parametric, no base feature after it | 1 / 1 | |
| Fillet5 (item 137) read and parametric | 0 / 1 | the sweep's faces split otherwise within the rounding's reach |
| Fillet5's edges found | 3 / 4 | one edge reference lost in the file; one of the three found by its place |

`f3d.sweep_carried` (`tools/cli/f3d-sweep-carried-test.cmake`) checks item
19 on the replay's body while the design waits in the lab queue: parametric,
verified, its inputs read or inferred, no retry on the file's exact state
and no base feature after it in its component.

### Second round: the kernel's search for the rounding's start (port patch 3056)

The split of the groove's faces was not the cause. Run outside the import
on the two bodies before the item (the replay's 87 faces, the file's state
397), the rounding of the fin's top edge alone fails on the replay's and
builds on the file's, and the geometry kernel's trace shows where they part
before any walk: the ball is wider than the fin's top, so the kernel's
search for a start (the edge overflow, `StartSolOverflow`) goes on from the
top across its inner edge, down the fin's inner side (the strip), across
the groove's face and onto the next face beyond, the inner wall of the
thread's last turn (radius 23.955). On the replay's body that wall is an
exact cylinder (mitcad#2836's construction) whose axis lies 9e-8 rad off
the fin's; in the section's plane the two are lines along the axis about a
ball apart, and the section on their unbounded surfaces was solved
3.3e7 mm up, where the tilt makes them exactly a ball apart. From there the
search crossed the fin's outer side at its bottom edge onto its foot, 20 mm
below, and every walk from that start failed. On the file's body the wall
is a B-spline: no section there, and the search makes the strip's side roll
on the top's inner edge, the ball on the fin's outer side, which builds.

Port patch 3056 counts a section on the unbounded surfaces whose contact
lies farther from its face than the ball is wide as none
([fillet-overflow-section-near-its-faces-3056.md](../../../third_party/vcpkg-ports/docs/fillet-overflow-section-near-its-faces-3056.md)).
On the replay's body the rounding then builds as on the file's (four faces
more, 0.800 mm³ taken away on either), and in the import:

| Group (the design, 145 items) | Achieved / target | Cause of the gap |
|---|---|---|
| design features parametric | 136 / 137 | Extrude3 (item 93): its profile names a curve its sketch no longer has, mitcad#2739 |
| Fillet5 (item 137) read and parametric, verified, no retry on the file's exact state | 1 / 1 | |
| Fillet5's edges found | 3 / 4 | one edge reference lost in the file (its faces are not in the model where the item was made); one of the three found by its place |
| Extrude6 (item 19) read and parametric, no base feature after it | 1 / 1 | |

Both items' inputs are inferred (an edge found by its place for item 137,
the outline's projections for item 19). The final bodies' comparison
with the file's is as before the round. `f3d.sweep_carried` now checks
items 19 and 137.

The item after it, the circular pattern C-Pattern1 (item 138, five copies
of the fin), is parametric only from the file's state before its own
operations: a base feature (the file's state after item 137 in the nut)
comes before it, as it did before this round behind item 137's own
fallback. From the replay's bodies the pattern of the extrusion alone
leaves a copy's new face (1.856 mm², a fin's foot) 0.357 mm off the
file's and the change 2.4 % off; the pattern of the extrusion and the
rounding runs out of the item's time (the rounding of the fin's three
edges takes 8 s on the nut: its two foot edges fail in the geometry kernel
at first, on the file's body as on the replay's, before the dressup's
other ways build them). The narrow test prints that base feature as the
next item's start and does not count it against item 137.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the copies of the fin's rounding take longer than the item's time; the extrusion's copies alone are not the file's (above); unchanged by this round |

### The circular pattern of the fin on the replay's body (mitcad#3375)

C-Pattern1 (item 138) copies the fin of item 136 and its rounding (item
137) four times about the nut's axis (elements at 72° steps), Adjust. The
file selects both features; the import tries the extrusion alone first
(its read objects without the rounding), then both.

**The extrusion alone is not the file's.** The miss trace of its result
against the file's state after the item shows every copy's top and foot
faces (1.856 mm² each, at z = 41.432 and 21.432) as faces the file does
not have, up to 0.357 mm from the file's nearest face, and the file's
copies with rounding faces (4.84, 3.92, 4.17, 3.48, 0.36 and 0.04 mm²)
that the result lacks: the file's copies are rounded. The definition of
both features is the one to match.

**Why the copies' rounding ran past the item's time.** The rounding of
the fin's three edges, traced step by step on the nut (87 faces):

| Step | Seconds |
|---|---|
| all edges together at their exact size (two groups the kernel rounds apart: the top edge, the two foot edges), the kernel fails | 3.4 |
| the top edge alone at its exact size, built | 0.2 |
| the two foot edges at their exact size, the kernel fails | 3.2 |
| the narrow faces continued, fails | 0.03 |
| the foot edges 0.1 % smaller, built | 0.8 |

The foot's inner edge is concave: its rounding of radius 2 runs down the
nut's cylinder by 2 mm, to where that cylinder ends (the fin's foot lies
20 mm below its top, 2 mm above the cylinder's lower edge), so its
contact lies exactly on that edge: the kernel cannot build a rounding
that takes a face away exactly, and the existing 0.1 % smaller retry
builds it. On the pattern's four copies (eight groups, one fillet of four
sets) the first step alone took 16 s, as the kernel computes every
group's failure, and the item's time was over before the groups one by
one were built.

Change (`geometry/src/dressup.cpp`, `one_group_of_each_kind`): where the
groups are more than twice as many as their kinds (alike sets, edges of
the same curve type and length: the copies of a pattern's rounding), one
group of each kind is built alone at its exact size first; where one
fails, all of them together would fail too (the kernel rounds the groups
apart), so they are not tried together, and the groups are built one by
one as before, the failed group first without its try at its exact size
again. Results are unchanged; on the pattern the rounding of the copies
now takes about 21 s instead of running out of the item's time (the
candidate evaluated in 22.5 s of its 25 s, built and checked).
`geometry.fillet_alike_groups` checks the route on a plate's ribs.

**The copies' rounding is still not the file's.** With the rounding built,
the pattern's result differs from the file's state at the copies: the
file's rounding faces there reach up the nut's cylinder to z = 42.69,
above the fin's top (41.432), and at the copy 55° below the x axis the
fin's outer side ends at z = 41.28 instead of 40.60 as at the original
(the import's check names that copy's rounding face, 6.02 mm², 0.355 mm
off). The fourth edge the file's rounding
names, which the import leaves out as an edge its history no longer has
("no edge between the faces named"), is the edge between the fin's top and
the nut's cylinder (the decoder's recipe names both faces; its stored arc
of radius 25 lies at the cylinder). At the original that edge does not
exist: the thread's groove opens behind the fin's top, so the top meets a
strip of the fin's own inner side. At the copies the cylinder goes on
above the fin's top and the edge is there, and the file's pattern rounds
it with the others at each copy.

Tried in the lab with that edge given to the copies (a fillet set's edges
rounded only where the body has them, the copies' names found by name;
not kept): the copies' top groups then hold two edges of opposite
convexity on a top face 0.54 mm wide, the convex outer edge and the
concave inner one, both radius 2. The geometry kernel does not build them
at their exact size ("the computation of the rounding along an edge
fails"), the narrow faces continued fail ("the fillet is wider than the
face beside its edge and would take that face away, but cannot meet the
face beyond it"), and so does the 0.1 % smaller retry ("cannot join the
roundings at a vertex where 2 roundings and 3 sharp edges meet"). The
file's result there is one S-shaped blend that takes the top face away,
down the fin's outer side and up the nut's cylinder.

The item is matched only from the file's state before its own operations,
as before (its base feature printed, not counted, by `f3d.sweep_carried`).
The retry on the file's exact bodies (`--retry-bodies replace`, the nut
from the stored state 82 on) gives the same result at the copies, so the
cause is not the replay's bodies.

| Group (the design, 145 items) | Achieved / target | Cause of the gap |
|---|---|---|
| design features parametric | 136 / 137 | Extrude3 (item 93), mitcad#2739 |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the copies' rounding needs the edge between the fin's top and the nut's cylinder, which the original lacks; with it the kernel cannot build the two roundings of opposite convexity on the 0.54 mm top face |
| C-Pattern1's objects read | 2 / 2 | (the extrusion and its rounding) |
| the copies' rounding within the item's time | 1 / 1 | (this round) |
| Fillet5's edges found | 3 / 4 | the fourth exists only at the copies (above) |

What would make the item read and parametric: (1) the rounding's edge that
its history no longer has kept in the model as an edge rounded only where
the body has it, so that the pattern's copies round it (a fillet set's
field, the import keeping such an edge by the two faces its recipe names,
mapped to the replay's faces), and (2) the geometry kernel building a
convex and a concave rounding of one radius on the two edges of a face
narrower than their contacts, as one blend that takes the face away (an
OCCT port patch).

#### Second round: the file's blend at the copies measured (mitcad#3375)

The file's own body at the state before the pattern's last operation
(its base feature in the import, three copies rounded, the fourth not)
was measured in the geometry kernel's test harness. A cut through the
nut's axis across a rounded copy's middle gives the file's blend there as
two arcs of radius 2 tangent to each other (centres 4.00 apart):

| Arc | Centre (r, z) | Touches |
|---|---|---|
| convex | (23.537, 40.784) | the fin's outer side (r = 25.538), which ends at z = 40.784 |
| concave | (26.988, 42.813) | the nut's cylinder (r = 25), and passes through the fin top's outer edge (r 25.538, z 41.432), 2.002 from its centre |

So the blend is not one rolling ball on the fin's two top edges. It is the
concave edge's rounding (fin top against the cylinder) first: its ball,
wider than the 0.54 mm top, rolls on the top's far edge (the outer one).
Then comes the rounding of the edge that leaves between the fin's outer
side and that new face, tangent to it. Both are rolling balls of radius
2. The concave arc then runs on past the cylinder's end at z = 42.68
onto the rim's cone above it.

On the copy the file left unrounded:

| Step | Result |
|---|---|
| both top edges in one rounding (the geometry kernel) | builds, but as the original's rounding (a face of 6.02 mm², the outer side down to 40.60): not the file's |
| the concave edge alone | builds; its ball centre (26.986, 42.812) is the file's within 2 um |
| then the edge it leaves along the outer side, radius 0.5 | builds |
| then that edge, radius 1, 2 or 2.2 | fails at one end: the corner at the vertex near the lens's tip ("Failed to find edge") |

Where it fails: past the fin's tip the concave rounding leaves a small end
face (0.474 mm²). The fin's outer side and that end face meet at the
vertex along two edges, one along the old top edge and one turning up
across the tip. The second rounding's spine runs on tangentially from the
edge against the concave face onto the first of these and ends at that
vertex. There only the stripe's own two support faces meet. The corner
(`PerformOneCorner`, which hands it to `PerformIntersectionAtEnd` and then
`PerformMoreThreeCorner`) looks for a further edge round the vertex in the
stripe's support face and finds none. The file ends that stripe with its
radius-2 section across the end face (0.359 mm² left of it), short of
the vertex.

Not reached: the port patch for that corner (a stripe that ends where its
two support faces meet again, ended by its section across the face at the
end), the dressup's way for a convex and a concave edge of a face narrower
than their contacts (the concave one first, then the convex one on the
edge it leaves), the fillet set's edges rounded only where the body has
them, and the import keeping the edge its history no longer has by the
two faces its recipe names.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the file's blend at the copies understood (its construction) | 1 / 1 | |
| its first rounding (concave, rolling on the far edge) in the geometry kernel | 1 / 1 | |
| its second rounding (convex, on the edge left) in the geometry kernel | 0 / 1 | the corner at the vertex where the stripe's two faces meet again |
| C-Pattern1 (item 138) from the replay's bodies | 0 / 1 | the above, and the model and import parts not made |

#### Third round: the convex rounding run on to the fin's tips (mitcad#3375)

Measured in the OCCT lab on the same body (the file's state before the
pattern's last operation, the copy it left unrounded), after the concave
edge's rounding of radius 2, with the dressup's contour rule
(`StopChainsAtTurns`, as `mitcadblend` gives it).

**Why the second rounding's contour stopped at that vertex.** The fin's
outer side and the end face the concave rounding leaves at each tip meet
along two edges: one along the top's old edge and one rising to the tip.
At the vertex between them (the "Failed to find edge" vertex) there are
only these two edges, both between the same two faces, and the two faces
come tangent there (within the angular tolerance, 0.01 rad). The geometry
kernel's contour building (`ChFi3d_Builder::PerformElement`) goes on at a
vertex where the faces come tangent only when the edges continue each
other within that tolerance (else the walk is to end in a point at the
vertex): here they turn by 0.01002 rad, so the contour stopped there, and
the corner found no third face to end it on. At the mirrored vertex near
the other tip the turn is 0.00917 rad and the contour runs on.

**Run on, the rounding is the file's.** Tried in the lab (not kept): the
contour goes on into the next edge at a vertex where only its two edges
meet, both between the same two faces (there is no face there to end a
stripe on), in the tangent-faces test and in the `StopChainsAtTurns` stop
alike, in both directions of the progression. The rounding then builds,
and its faces are those of the file's rounded copies (one turned onto the
unrounded copy, points along each face's edges measured against the file's
faces there):

| Face | Area (mm²), the replay / the file | Farthest from the file's faces |
|---|---|---|
| the convex rounding along the concave face | 4.16570 / 4.16567 | 0.05 µm |
| the concave rounding (what the convex one leaves of it) | 3.49309 / 3.47749 | 0.16 µm |
| the convex rounding run on along the end face, to each tip | 0.367 and 0.373 / 0.359 each | 0.048 mm |
| the end face's rest beside it | 0.055 / 0.045 | 0.069 mm |

So the file's blend at the copies is the concave edge's rounding (its ball
rolling on the top's far edge), then the rounding of the edges it leaves
along the fin's outer side, one contour from tip to tip.

**Its ends at the tips are not built.** The result is not a valid solid
(faces reversed, the volume 590 mm³ off). At each tip the blend's last
section has one contact on the fin's side, on its edge with the nut's
cylinder 0.15 mm below the side's old top corner (z = 41.280; the contour
ends at the vertex at z = 42.118, one edge further up), and the other on
the edge between the end face and the concave rounding (the faces are
tangent along it), 8 µm from the nut's cylinder, near the vertex where the
end face, the nut's cylinder, the concave rounding and the rim's cone meet.
The two edges have no face in common, so the corner of one stripe
(`PerformOneCorner`) finds no face at the end and hands the end to
`PerformIntersectionAtEnd`, which works with the faces round the contour's
end vertex (the side, the end face, the nut's cylinder: the concave
rounding is not among them). It cuts the blend's prolongation with the end
face, which the blend touches: a sliver of 0.019 mm² between the last
section and the cut on the nut's cylinder, and a closed edge of 0.197 mm
at the second contact. At the other tip the end face it makes reaches
1.9 mm down the fin's side.

The file ends the blend by its prolongation, cut by the nut's cylinder from
the first contact (the tip's edge at z = 41.280) and by the concave rounding
from the second contact (an edge of 0.185 mm), the two cuts meeting on the
nut's cylinder (z = 42.384).

The contour change alone was not kept: it turns the failure into an
invalid solid. With it the lab's shared regression set (149 cases) gave
the same results as without it but for one offset case (an arc join, its
volume 1.3e-5 off and its edges listed in another order), not settled
between the change and the run.

Not reached, in order: (1) the corner of a stripe whose last section's two
contacts lie on edges away from the contour's end vertex and of no common
face: the blend prolonged past that section and cut by the face across each
contact's edge (here the nut's cylinder and the concave rounding) up to
where the two cuts meet; with it the contour change above goes into a port
patch, tested on a body of that shape; (2) the dressup's way for a convex
and a concave edge of one radius on a face narrower than their contacts:
the concave one first, then the convex edges it leaves along the side;
(3) a fillet set's edges rounded only where the body has them, and the
import keeping the edge its history no longer has by the two faces its
recipe names; then `f3d.sweep_carried` checks item 138.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the second rounding's contour through the vertex where its faces meet again | 1 / 1 | (in the lab, not kept) |
| its main faces against the file's (within the import's tolerance) | 2 / 2 | |
| its pieces at the tips against the file's (within the corner patches' 0.3 mm) | 2 / 2 | |
| its ends at the tips built valid | 0 / 2 | the end's contacts on edges of no common face, away from the end vertex: the end cut by the end face the blend touches |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the above, and the dressup, model and import parts not made |

#### Fourth round: the ends at the tips need a corner of their own (mitcad#3375)

With the contour change in the OCCT lab again (not kept), the second
rounding's ends were traced at several radii, the first rounding made both
as plain OCCT and with the dressup's options (the same ends either way):

| Radius of the second rounding | Its last section's second contact | Result |
|---|---|---|
| 1.5 | on the end face's edge with the nut's cylinder | valid (the first contact's edge is on the nut's cylinder too: one face at the end, the usual corner) |
| 1.9, 1.99, 1.998, 2, 2.002, 2.01 | on the end face's edge with the concave rounding (tangent there) | not valid, the volume 571 to 592 mm³ off |
| 1 (the third round's run, with the contour run on) | | not valid either |
| 1 and 2 without the contour change | | "Failed to find edge" at the vertex where the side and the end face meet again |

At radius 2 the second contact lies 0.178 mm from the nut's cylinder face
(the nearest point of it is the vertex where the end face, the nut's
cylinder, the concave rounding and the rim above meet; the 8 µm of the
third round is the distance to the cylinder's unbounded surface). It is not
a point of the nut's cylinder within any tolerance, so the end cannot be
taken as the usual corner on one face.

What the end needs: the blend prolonged past its last section and cut by
the nut's cylinder from the first contact and by the concave rounding from
the second. On the kernel's first rounding those two faces meet only at
that four-face vertex; on the file's they meet along an edge of 0.10 mm
(from z = 42.361 to the point 42.384 where the file's two cuts end), so
the first rounding differs from the file's there as well (within 0.1 mm).
`PerformIntersectionAtEnd`, where the end goes, works with the faces round
the contour's end vertex (the side, the end face, the nut's cylinder), and
the concave rounding is not among them. This is a corner the fillet code
does not have (an end cut by the faces across both contacts' edges, away
from the end vertex, through a vertex of four faces), not a change to an
existing one; it was not written this round.

A body of the same shape built from primitives (a cylinder of radius 25
up to z = 42.361 with a cone above it, a fin of radius 5.185 bulging
0.538 out, its top at 41.432) does not reach the case: its concave
rounding already fails at the tips ("OneCorner : bouchon non ecrit"),
where the file's body builds it. The rim above the file's cylinder is not
a plain cone (its seam edge is an arc of 3.93 mm), so the test body for
the contour change needs that rim measured first.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the contour change's case without the file (a body of that shape) | 0 / 1 | the primitive body's concave rounding fails first; the rim's shape not yet measured |
| the second rounding's ends at the tips (radius 2) | 0 / 2 | a corner the fillet code does not have (above) |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the above; the dressup order, the fillet set's edges and the import's edge by its faces wait for it |

#### Fifth round: the contour change kept, with a body of that shape (mitcad#3375)

The rim above the file's nut cylinder is the cylinder's top edge rounded
with 5 (a torus about the axis at z = 42.361, tube radius 5 about a circle
of radius 20, tangent to the cylinder). Built from primitives that way (the
cylinder of radius 25 from z 18.432 to 47.361, its top edge rounded with 5,
the fin of radius 5.18535 bulging 0.538 out, its top at 41.432), the body
reproduces the case: the concave rounding builds, the side's edge it leaves
is 3.5891 long (the file's 3.5884), and the second rounding's last
sections at radius 2 end on the same edges as on the file's body (the
points the same within 0.1 µm).

Port patch 3375 (the contour change, now kept: only between edges of one
convexity, so that a rim split where its faces come tangent still stops
there) is tested on that body: the side rounded with 1.25 and 1.5 as one
contour of five edges from tip to tip, valid (1 too in the OCCT lab; in the
release build its end's corner on the nut's cylinder leaves that face's
wire crossing itself); without the patch three
edges and "Failed to find edge" (`geometry.port.3375`, lab case
3375-fin-convex-after-concave). Radius 2, the file's, is built but not
valid: its ends need the corner above, not written.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| a body of the case's shape without the file | 1 / 1 | |
| the second rounding's contour through the vertex where its faces meet again (port patch 3375, tested) | 1 / 1 | |
| the second rounding's ends at the tips (radius 2) | 0 / 2 | a corner the fillet code does not have: the end cut by the nut's cylinder and the concave rounding, which meet only at a vertex of four faces |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the above; the dressup order, the fillet set's edges and the import's edge by its faces wait for it |

## A counterbore's rim rolled on the ring's sharp outer edge (mitcad#3689)

`b73d0e72` (19 items, the first link of the fallback chain of 6.12.2026)
is a knob revolved about its axis: a tube, a flange out to radius 7.5 up to
16 mm, its top rim chamfered 3 (Chamfer1) and its side rounded with 10
into that chamfer (Fillet1, item 8), which leaves a strip of the chamfer
0.07 wide, the rounding going on from it tangentially; a counterbore of
radius 4 (Extrude3) leaves the top a ring 0.5 wide (radius 4 to 4.5).
Fillet3 (item 10) rounds the counterbore's rim with 1. It fell back: the
volume it took away 41.75 mm³ against the file's 3.2757.

The first deviation is item 10 itself: the replay's body before it is the
file's state 7 (Fillet2 verified at 3.0e-8, 1437.53 mm³ both). The ring is
narrower than the rounding reaches on it (1), so the kernel's overflow
(port patches 0011 and 0013) crossed the ring's outer edge, a sharp convex
edge of 45 degrees to the chamfer's strip, found the ball's contact on the
strip's cone past its far edge, crossed that edge (the rounding of 10
continues the strip tangentially) and took the ball touching the rounding
of 10: its centre 2.17 below the top. The file's ball rolls on the ring's
outer edge (its centre 0.866 below the top at radius 5): the section
between the counterbore's wall, the ring's plane and that ball, revolved,
is 3.2757274 mm³, the file's change to its fourth digit. The existing
cliff rule (a side whose ball would touch the face just beyond a sharp
convex edge rolls on that edge) did not apply, as the ball touched a face
further on.

Fixed in the OCCT port (patch 3689,
[fillet-roll-on-a-cliff-3689.md](../../../third_party/vcpkg-ports/docs/fillet-roll-on-a-cliff-3689.md)):
the side keeps the cliff while it goes on across tangent edges and rolls
on it where its ball touches a face further on. The import lab: 19 of 19
items parametric and verified, Fillet3 at 4.3e-8 of its state, the
modelling inputs 15 read, 0 inferred; the body 2276.345 mm³, +0.0053 % of
the stored one. The design's line in `f3d.corpus_designs` checks it.

| Group (the design, 19 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 19 / 19 | |
| feature inputs read | 15 / 15 (0 inferred, 0 fallback) | |
| sketches imported, on the right plane | 4 / 4, 4 / 4 | |
| linked curves as projections | 6 / 6 (2 per sketch on a face) | |
| placements correct, visibility | 1 / 1, 1 / 1 (one component, one body) | |

#### Sixth round: the dressup's order has no case to build yet (mitcad#3375)

Before writing the dressup's way for a convex and a concave edge of one
radius on a narrow face (the concave one first, then the convex edges it
leaves along the side), the test body of the fifth round was rounded both
ways at several radii (OCCT lab, with port patch 3375):

| Radius of both top edges | Both in one rounding | The concave edge alone (the first step) | Then the convex edges it leaves |
|---|---|---|---|
| 1, 1.25, 1.5 | fails (a contour's walk) | fails | |
| 2, the file's | fails (the corners at the tips) | builds | built, not valid (the ends at the tips, above) |

The concave edge's rounding builds only at the radius where its ball is
wide enough to roll on the top's far edge all along, and there the second
step needs the corner at the tips. So the dressup's order would build no
case today: written now, it could not be tested on any body, and on the
file's design it would end where the kernel's second step does. The same
holds for the fillet set's edges rounded only where the body has them and
the import's edge kept by its two faces: item 138 comes in parametric only
when the corner exists. They were not written this round; the corner (an
OCCT port patch: the blend's end cut by the faces across both contacts'
edges through a vertex of four faces) comes first.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the dressup's order (concave first, then the convex edges it leaves) | 0 / 1 | builds no case before the corner at the tips exists: not written |
| the fillet set's edges where the body has them; the lost edge by its faces | 0 / 1 | the same |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the corner at the tips (above) first |

#### Seventh round: the corner at the tips tried, handed over (mitcad#3375)

On the test body at radius 2 (OCCT lab, port patch 3375 in place), traced
in `ChFi3d_Builder::PerformIntersectionAtEnd`, which the one-stripe corner
hands the end to:

1. The end does not get as far as cutting: the end face's edge with the
   nut's cylinder at the contour's end vertex is a tangent edge (the end
   face is the concave rounding's end piece, touching the cylinder), so
   the function hands the end to `PerformMoreThreeCorner` (the corner
   filled with a surface). That filling is the sliver and the closed edge
   of the third round.
2. Tried: with both contacts on edges away from a vertex of three faces,
   the end is cut instead. The faces to cut it with were then wrong on
   both sides: along the fin's side the walk took the nut's cylinder twice
   (across the contact's edge and across the side's edge above it), and
   along the end face it stopped at the vertex of four faces without the
   face across the second contact's edge. Tried: the same face not taken
   again, and the walk ended with the faces up to the one across that
   edge, those between at the vertex too. The faces were then the
   cylinder, the rim's torus and the concave rounding, as expected.
3. The blend prolonged along its spine crosses neither the cylinder's edge
   with the torus nor its edge with the end face. Tried: the blend also
   prolonged across its section (past the second contact, as the file's
   blend runs on past it over 0.185 mm). The cut on the cylinder is then
   found, from the first contact (z = 41.280) up to the cylinder's top
   circle (z = 42.361), but it reaches that circle at 13.5 degrees about
   the axis, past the vertex of four faces (13.0 degrees). On the way it
   passes below that vertex, through the end face's wedge, which is a few
   micrometres thick there (the second contact lies 8 µm from the
   cylinder's surface). The torus gave no crossing at one tip, and the
   result was still not valid.

What the end needs, from the file's own faces there: the end face's wedge
between the vertex of four faces and the second contact goes. The nut's
cylinder and the concave rounding grow over it and meet along a new edge,
their intersection from that vertex down to where the blend's cut reaches
it. The blend is then cut by the cylinder from the first contact up to
that point and by the concave rounding from there to the second contact,
and what is left of the end face is a sliver of two edges (the file's,
0.045 mm²). The fillet's ends cut faces round a vertex and keep the faces
beyond them; none rebuilds a neighbouring face and makes a new edge
between two faces that touch only at a point. That is new construction in
the fillet code, not a change to the existing end. It was stopped there,
after about half an hour of the lab (none of the tries kept), so that the
ticket can be handed over.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the end's faces found (the cylinder, the torus, the concave rounding) | 1 / 1 | (in the lab, not kept) |
| the end's cut on the cylinder | 1 / 1 | (in the lab, not kept: the blend prolonged across its section) |
| the second rounding's ends at the tips built valid (radius 2) | 0 / 2 | the end face's wedge would have to give way to the cylinder and the concave rounding meeting along a new edge |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the above |

#### Eighth round: the file's end measured against the kernel's first rounding (mitcad#3375)

Before writing the corner, the file's faces at a rounded copy's tip (the
file's state before the pattern's last operation, the copy turned onto the
unrounded one) were measured against the faces the kernel's first rounding
leaves on the test body of the fifth round (the concave edge rounded with
2; OCCT lab, port patch 3375 in place). The two bodies agree away from the
tip: the vertex of four faces (the end face, the nut's cylinder, the
concave rounding and the rim's torus) is the file's within 0.4 µm.

The file's blend at the tip is two faces: its main face between the fin's
side and the concave rounding, and a tip piece between the side and the end
face (the contour run on, as in the third round). The tip piece's end is
cut along two edges that meet at one point P, 0.104 mm from the vertex of
four faces:

| The file's edge at the end | Against the kernel's first rounding |
|---|---|
| the cut by the concave rounding, from the second contact to P (0.185 mm) | on the concave rounding's own face, within 20 nm all along; P within 7 nm |
| the concave rounding's edge from P to the vertex of four faces (0.104 mm), with the nut's cylinder on its other side | on the concave rounding's face within 4 nm; P lies 12.7 µm from the rim's torus and 0.05 µm inside the cylinder's radius (where the cylinder and the torus are tangent) |
| the cut by the nut's cylinder, from the first contact on the side's tip edge (z = 41.280) to P (1.223 mm) | on the cylinder's surface (radius 25.000000 at eleven points), but up to 0.19 mm outside the cylinder's face: under the fin's side (from the first contact up to z 41.70) and under the end face (above it); at most 26 µm below them |

So the concave rounding does not need to change: the file's cut by it and
its edge with the cylinder lie on the kernel's face as it is (this
corrects the seventh round, which had the concave rounding growing over the
end face's wedge). What the file's end has and the kernel's does not is on
the cylinder's side: the blend's end takes away a strip of the fin's side
at its tip and of the end face, at most 26 µm thick, down to the nut's
cylinder, and the cylinder's face grows over the uncovered strip up to the
cut. The cylinder is one of the three faces round the contour's end vertex
(the side, the end face, the cylinder), but the cut lies on its surface
beyond its face's boundary, the side's tip edge above the first contact and
the end face's edge with the cylinder both go, and the side and the end face
are the blend's own support faces there (the blend touches them, so a cut by
either of them is tangent, the sliver of the third round). The fillet
code's ends cut the faces round a vertex inside those faces (new edges on
them, the faces rebuilt from their own boundaries); none extends a face
over a strip its blend takes away from the faces beside it. That is the
construction the end needs, in OCCT's fillet code (a port patch): the
blend's prolongation cut by the surface of the face across the first
contact's edge (here the nut's cylinder) and by the face across the second
contact's edge (the concave rounding, inside its face), meeting at P; the
face across the first contact rebuilt over the strip between its old
boundary and the cut; the support faces trimmed at the contacts. With it
the dressup's order (the concave edge first, then the convex edges it
leaves), the fillet set's edges rounded only where the body has them, the
import's lost edge kept by its two faces and the check of item 138 in
`f3d.sweep_carried` follow, as in the earlier rounds.

The deviation is beyond the import's geometric tolerance (26 µm against
0.01 mm), so an end cut by the faces the kernel has there would not be the
file's even where it could be built. Nothing was changed this round (the
port patch and the tests are as before); the OCCT lab ran only the
measuring scripts.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the file's end at a tip measured against the kernel's first rounding | 1 / 1 | |
| the cut by the concave rounding inside the kernel's face | 1 / 1 | (the file's, within 20 nm) |
| the cut by the nut's cylinder inside the kernel's face | 0 / 1 | up to 0.19 mm outside the face, under a strip of the side and the end face at most 26 µm thick that the end takes away: a face extension the fillet code does not have |
| the second rounding's ends at the tips built valid (radius 2) | 0 / 2 | the above |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the above; the dressup's order, the fillet set's edges, the import's lost edge and the `f3d.sweep_carried` check wait for it |

#### Ninth round: the ends at the tips built, along the concave rounding's edge (mitcad#3375)

In the OCCT lab, on the test body of the fifth round (both 3375 patches in
place, the concave edge rounded with 2 first). The second rounding's last
section at each tip has its first contact on the fin side's edge with the
nut's cylinder (z = 41.280). Its second contact is on the end face's edge
with the concave rounding, 0.179 mm from the vertex of four faces. The
blend's surface, grown past its bounds, was measured against the faces
there:

| Along the end face's edge with the concave rounding, from the vertex of four faces | Off the cylinder | Off the blend's surface | Off the blend's cut by the cylinder |
|---|---|---|---|
| 0.052 mm | 0.7 µm | 5.1 µm | 43 µm |
| 0.095 mm | 2.3 µm | 2.3 µm | 2.3 µm |
| 0.106 mm | 2.8 µm | 1.7 µm | 11 µm |
| 0.179 mm (the second contact) | 8.1 µm | 0 | 84 µm |
| 0.291 mm | 21 µm | 0.15 µm | 192 µm |

So the end needs no face extended beyond what the kernel has. The blend's
cut by the cylinder reaches the concave rounding's edge 0.095 mm from the
vertex of four faces (the file's corner P: 0.104 mm). From there to the
second contact the edge lies on the blend within 2.3 µm, and from there to
the vertex on the cylinder within 2.3 µm. The file's end is that, within
the import's tolerance: the cut by the cylinder from the first contact to
P, the blend's end along the concave rounding's edge (the file's edge from
the second contact to P runs on the concave rounding's face, and the
blend lies within 0.15 µm of that edge up to 0.29 mm from the vertex,
where the file's second contact is), and the edge from P to the vertex
between the cylinder and the concave rounding.

Port patch 3375-chfi3d-blend-end-cut-by-the-face-beyond-its-contact-edge
(`ChFi3d_EndAlongTangentArc`, the port's notes) builds that end. The
cylinder grows up to the cut and to the edge from P on, and the end face's
edge with the cylinder goes. On the test body the side's rounding with 2
is valid: 12 faces, 0.11556 mm³ taken away, tolerances at most 0.0076.
Against the file's faces at a rounded copy (the second round's
measurements):

| Face | The kernel now | The file | The kernel before (third round, not valid) |
|---|---|---|---|
| the convex rounding along the concave face | 4.16719 mm² | 4.16567 | 4.16570 |
| the concave rounding's rest | 3.49416 | 3.47749 | 3.49309 |
| the tip pieces | 0.356 and 0.358 | 0.359 each | 0.367 and 0.373 |
| the end faces' rests | 0.046 and 0.047 | 0.045 | 0.055 |

(The concave rounding's rest is larger by 0.008 mm² at each tip: the file
cuts it from its second contact 0.29 mm from the vertex, the kernel's
second contact lies 0.18 mm from it, and between them the blend lies
within 0.15 µm of that face.)

On the replay's state before the copies' rounding (the rounding's dumped
input of the bundle check's `cli.f3d_pattern_fin_rounding`, its state with
the four copies unrounded), at each copy where the nut's cylinder rises
above the fin's top, the concave top edge (the fourth edge Fillet5 names)
was rounded with 2 first, then the edge it leaves along the fin's outer
side with 2 (MitCad's options, `mitcadblend`):

| Copy | The concave edge | Then the edge along the side | The top's volume |
|---|---|---|---|
| 234° | valid | valid, 108 faces | |
| 306° | valid | valid, 108 faces, tolerances at most 0.0075 (the body's own 0.0116 elsewhere) | adds 0.609 mm³; the outer top edge alone (the replay's rounding today) takes 0.782 mm³ away |
| 18° | valid | valid, 108 faces | |
| 162° | fails ("contour 1: 1 edges", no result) | | |

The difference at a copy, 0.609 + 0.782 = 1.391 mm³, is the file's gap at
each S-shaped copy (1.40 mm³, mitcad#5412's volumes). The copy at 162°,
where the cylinder's helical top edge ends inside the fin's lens, is a
case of its own: the kernel does not round the fourth edge there, and
neither did the file (the tenth round).

What is left of the ticket's chain for C-Pattern1 (item 138), in order:

1. The dressup's order (`geometry/src/dressup.cpp`): where a fillet set's
   group holds a concave and a convex edge of one radius bounding a face
   narrower than their contacts and the group fails, the concave edge
   first, then the edges the first rounding leaves between the convex
   edge's other face and the faces it generated (the side's edge from tip
   to tip). The kernel builds both steps now.
2. A fillet set's edges rounded only where the body has them, the import
   keeping Fillet5's fourth edge by its two faces (the fin's top
   `F143:start(r{c4[c5,c5]#0,c5[c4,c4]#0})` and the nut's cylinder
   `F17:side(c7)`), so that the pattern's copies find it by name.
3. The copy at 162° (the tenth round).
4. `f3d.sweep_carried` checking item 138.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| the second rounding's ends at the tips built valid (radius 2), test body | 2 / 2 | (port patch 3375-chfi3d-blend-end-cut-by-the-face-beyond-its-contact-edge) |
| the end's faces against the file's (tip pieces, end faces' rests) | 4 / 4 | within 0.003 mm² |
| the two-step top on the replay's copies (234°, 306°, 18°) | 3 / 3 | |
| the top's volume against the file's at those copies | 1 / 1 | 1.391 against 1.40 mm³ |
| the copy at 162° | 0 / 1 | the concave edge fails in the kernel (the file kept it, the tenth round) |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 0 / 1 | the dressup's order, the fillet set's edges and the import's lost edge not written yet; the copy at 162° |

The bundle check then failed `geometry.port.3375` at radius 2: not valid,
the end face's wire at the second tip crossing itself. The port test builds
the body from cylinders placed where they belong, where the lab case moves
them there; rebuilt that way in the lab, the same failure. The contact's
curve on the end face looped 4 µm across near the spine's vertex where the
edges turn: there the guide bends faster than the ball moves (its curvature
times the contacts' mid-point's distance from it, k (M − G)·n, up to 4.0),
the sections run back, and the approximation between the walk's points
followed them. The same patch now computes such a stripe again with its
guide eased there, within 3.4 µm of its course (the port's notes,
`fillet-contour-where-its-faces-meet-again-3375.md`, "The guide eased where
the contacts' curves loop"). Radius 2 on the test's body: valid, 12 faces,
0.11556 mm³ taken away, tolerances at most 0.0082; the replay's copies as
above.

#### Tenth round: the order, the edge and the copy the file did not round (mitcad#3375)

**The order.** `round_edges` (`geometry/src/dressup.cpp`) already rounds a
foot corner's convex edges after its concave ones (`FootCorners`), but one
corner at a time, with every other corner's edges in the first build. With
several fins that first build holds the other fins' pairs, which do not
build together, so no corner's passes succeed. Where none does, each
corner's part in its own group of edges the kernel rounds apart is now
tried on its own (`in_apart_groups`). The parts that build are then made
one after the other, each with its concave edges first and its convex ones
after, and all the other edges last, in one build. The foot's two edges,
whose concave one does not build alone, are among those last.

The feet come last for a reason. Until bundle-dev-1233 the first build held
the feet and every top's concave edge. That build succeeded; the pass along
the tops' convex edges after it was built by the kernel and then refused by
the dressup's checks of its result, with three copies as with one fin. (The
trace did not say which check; it now names what failed.) Built group by
group, a top before its own foot, all three copies came through. What the
fillet fell back on differed: two fins went group by group and got the
S-shaped top, one fin alone built at once with its top joined as its foot is.

| One fin's top and foot, radius 2: areas in mm² | the top's roundings | the foot's | left over |
|---|---|---|---|
| the file's S-shaped tops (234°, 306°, 18°) | 4.17 and 3.48 | 4.84 and 3.92 | none |
| two fins in one fillet, group by group | 4.167 and 3.494 | 4.845 and 3.919 | none |
| one fin in the kernel's single build | 4.845 and 3.919 | 4.845 and 3.919 | 1.330 |

The group by group way also built the foot at 162° 0.1 % smaller. The
kernel's error for all the groups named that foot, and a group so named was
not tried again at its exact size (mitcad#4855). But a lens's two roundings
are joined only where the whole build comes through, so its failure may be
another group's: such a group (`rounds_a_lens`) is now tried at its size.

Test: `geometry.fillet_lens_top_concave_first` (one lens top; one fin and
two with tops and feet, the top's two areas and every fin alike).

**The edge.** A fillet set may name edges it rounds only where the body
has them (`optional_edges`, the API reference's dress-ups). The import
writes Fillet5's fourth edge there, between the fin's top and the nut's
cylinder, found by the two faces (`core/import-replay/src/lost_edges.rs`).
The original lacks it, and the pattern's copies find it by its name.

**The copy at 162°.** The eighth and ninth rounds took the edge to exist
over part of the lens there. Read from the bodies (no run: the replay's
state before the copies' rounding and the file's state after the pattern,
both kept by earlier checks):

| At 162° | The replay's body before the rounding | The file's body after the pattern |
|---|---|---|
| the edge between the fin's top and the nut's cylinder | whole, 156.156° to 167.844° | still there, a circle's arc of radius 25 at the top's height, 157.308° to 166.692° |
| the fin's top | the lens, unrounded | the convex rounding only: 6.51 mm² in one face, where the replay's is 6.02 + 2 × 0.25 |
| the rounding of the concave edge | the kernel gives no result | none |

Beside the edge, the tip of the helical pocket in the nut's wall reaches
over the lens's end (its ceiling 0 to 0.013 mm above the edge's rounding
contact, up to 157.1°); the concave rounding's contact would cross it at
about 156.5°. The file has no rounding there: it left the edge as it is
and rounded the other three. The 0.35 mm² face at the rim, which the
mitcad#5412 section lists, is a sliver at most 4.4 µm off the plain wall.
At 234°, 306° and 18° the file's body has no edge left on that arc.

So a kernel that rounded the edge at 162° would take the copy about
1.4 mm³ away from the file's, and no port patch is needed. The pattern's
definition says it instead: a circular pattern of features names, by
copy, edges its fillets leave as they are (`unrounded_edges`, the API
reference's solid features). The import reads them from the file's body
after the pattern: an edge the original lacks, whose place at a copy still
lies on that body's edges at a quarter, half and three quarters of its
length, within the import's geometric tolerance, was not rounded there.
Its place is where its two faces meet, beside the curve the file stores
for it: that curve is older than the fin's top, which lies 0.5 mm higher
since (40.932 against 41.432). It is one reading: nothing is varied and no definition is
tried for it.

**The first bundle check** (bundle-dev-1229) showed that the edge was
still left out, so nothing after it was tried. The nut's wall is one face
joined of two features' faces, named by both in the file, and both names'
faces carry the stored curve: the import took them for two faces and did
not choose. The fin's foot edge, which is found, names the same joined
face, and now tells it. An edge's place was also looked for on the stored
curve itself, 0.5 mm below the edge; it is taken from the two faces now.

The row `db73863f` now holds #138 to its verified result carried on
(`carried:`), with no base feature between it and the item before it.
Nothing was imported in this round; the values are bundle-dev-1245's, where
all eight groups of the copies' edges were built together at their exact
size in 10.1 s (group by group before, 25 s for the definition).

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| Fillet5's edges named (item 137) | 4 / 4 | (three read, the fourth by its two faces, inferred) |
| the copies' concave edge as the file has it: rounded at 234°, 306°, 18°, left at 162° | 4 / 4 | |
| the kernel steps the copies need (the ninth round, OCCT lab) | 3 / 3 | |
| C-Pattern1 (item 138) from the replay's bodies, no base feature before it | 1 / 1 | |
| the copies' tops with the file's face areas (4.166 and 3.493 mm² against 4.166 and 3.477; 6.513 against 6.513 at 162°) | 4 / 4 | |

## A rounding over a boss's rounded foot that touches its edge (mitcad#3944)

`3a5fe9db` (25 items, the fifth link of the fillet and chamfer fallback
chain of 8.12.2026) is a plate 2 thick whose bottom outline is a hexagon
with a chamfered and rounded front; a boss of radius 10 stands 2 below the
bottom, its foot rounded with 2 (Fillet3), so that the foot's rounding
touches the bottom 12 from the boss's axis: exactly on the outline's back
edge, which the touching point splits in two (`…|F7:side(c28…)}#0` and
`#1`). Fillet10 (item 21) rounds the bottom outline's ten edges with 0.5.
It fell back with `the rounding of edge … reaches 0.500 mm along face
F7:end(…), where face F11:side(c19) rises from it 0.000 mm from the edge;
the rounding would cut that material away`.

The first deviation is item 21 itself: the replay's body before it is the
file's state 16 (Fillet9 verified at 4.4e-10). Since mitcad#3267 the
fillet looks for material standing in a rounding's band before the
geometry kernel tries it; the foot's rounding, whose loop on the bottom
touches the edge, is such material at 0 from the edge. The way over it
(the bottom rounded as if the boss were not there, the boss joined again
whole) gave the corner back beside the boss and was refused. Release
0.81.0, before mitcad#3267, built the item with the kernel (verified at
6.3e-5). Near the touching point the ball rolls on from the bottom onto
the foot's rounding, which goes on from the bottom tangentially, and takes
away the little of the foot beside the edge: the kernel's own rolling
ball. Fixed in the fillet (`geometry/src/dressup.cpp`, `fillet`;
`ProtrusionInBand::rounded_feet_at_edge_only`): where all the material
found in the band has rounded feet touching the edge (within 0.001 mm),
one plain try of the kernel at the exact size runs first (none of the
retries of a failed rounding: a design whose fillet has several candidate
definitions met the new try on each and ran out of the item's time with
them); a sharp foot, or a rounded one farther in, anywhere in a band
still goes the mitcad#3267 way, and chamfers are refused as before. The import lab: 25 of 25 items parametric
and verified, the modelling inputs 19 read, 0 inferred; the body 7983.956
mm³, +0.0003 % of the stored one. The design's line in
`f3d.corpus_designs` checks it; `cli.fillet_over_rounded_foot_at_edge`
is the case on a block.

| Group (the design, 25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 25 / 25 | |
| feature inputs read | 19 / 19 (0 inferred, 0 fallback) | |
| sketches imported, on the right plane | 6 / 6, 6 / 6 | |
| linked curves as projections | 35 / 35 (5 sketches on faces) | |
| placements correct, visibility | 1 / 1, 1 / 1 (one component, one body; 6 sketches hidden as in the file) | |
| features verified at the file's state within 1e-6 | 16 / 19 | Fillet10 at 6.3e-5 and the two items after it carrying it on: the kernel's rounding has 0.014 mm³ more volume, 0.28 mm² more area and 67 faces against the state's 65 (the final body 79 against 76); where on the body was not measured |

## A cap's rim rounded past ribs on the post under it (mitcad#3959)

`6e96826d` (16 items, the sixth link of the fillet and chamfer fallback
chain of 8.12.2026) is a post's cap: a post of radius 14.75, 25 high, six
ribs on its side (an off-centre circle of 30.5 extruded with a taper of 1
degree, joined, and patterned round the axis), each standing out of the
post up to 15.25 from its axis at the top; on the post a cap of radius 17 whose side
tapers inwards by 20 degrees. Fillet2 (item 10) rounds the cap's bottom
rim with 1.5; the rim's faces meet at 70 degrees, so the rounding reaches
2.142 along the cap's underside: past the ribs' outer sides (1.75 from the
rim), short of the post's side (2.25). It fell back with `the rounding of
edge … reaches 2.142 mm along face F7:start(…), where face
F5:inst2(F4:side(c6[c5,c5]#0)) rises from it 1.750 mm from the edge; the
rounding would cut that material away` (release 0.84.0 and dev the same;
release 0.81.0, before mitcad#3267, built it with the kernel's rolling
ball, which bent the rounding round the ribs: 34 faces against the file's
23, 0.7 % of the item's volume off, so it fell back there too).

The first deviation is item 10 itself: the replay's body before it is the
file's state 10 (Fillet1 verified at 8.8e-7). The file's state 11 has 6
faces more than state 10 (17 to 23), 107.97 mm³ and 150 mm² less: a plain
rounding all round the rim (its section's area times its centroid's path,
107 mm³), the underside left in six pieces between the ribs (+5), one
rounding face (+1), the ribs' sides grown up to the rounding (no new face).
That is the way over material standing in a band (mitcad#311, mitcad#3267:
the face rounded as if the material were not there, the material joined
again), which found nothing to take: on the underside's outer side, near
the rim, the post and the ribs are one piece of material, whose walls (the
post's side inwards, each rib's side outwards) bound it on the side of no
set of them, and the fillet was refused. Three causes, each fixed in
`geometry/src/cutouts.cpp`:

1. `regions_at`: a region on the face's outer side not taken whole is split
   along its walls farther from the edge than the rounding touches (the
   post's side), and each part past them is taken on its own (a rib's part
   past the post's surface, 2.359 mm³ each), its tool bounded by its own
   wall and out of the material behind the far walls.
2. The corner test of a region against its walls' sides: the corners of
   four of the six parts lay 2e-8 from their ribs' cones (the patterned
   copies) and the classifier of `side_of`'s cone solid put them outside;
   a corner on the wall's own surface (within the body's tolerance) is on
   it now.
3. `side_of` built a cone wall's side from the apex (870 away for a taper
   of 1 degree). Merging the grown rib side with the rib's face
   (`merged_on`, `ShapeUpgrade_UnifySameDomain`) moved one face's curves
   onto the other's surface by the distance between the surfaces' origins
   along the axis, which on a cone is not the distance along the cone: the
   curves lay 0.13 off and the six merged faces were invalid (curve on
   surface and same-parameter checks). The side is now built on the face's
   own surface (origin, reference radius, axis, seam, angle; its v range
   set over the reach on the face's nappe), so nothing is moved.

The import lab after the fix: 16 of 16 items parametric, Fillet2 verified
at 9.3e-7 of the file's state 11 (1.1 s), the final body 27180.885 mm³,
+0.0001 % of the stored one, the replay matching the stored bodies. The
same design in two other files (`56e7833b`, `f2c068d5`) comes in the same
way. The design's line in `f3d.corpus_designs` checks it;
`cli.fillet_over_ribs_past_post` is the case on a post with three ribs.

| Group (the design, 16 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 16 / 16 | |
| feature inputs read | 10 / 10 (0 inferred, 0 fallback) | |
| sketches imported, on the right plane | 6 / 6, 6 / 6 | |
| linked curves as projections | 25 / 31 | Sketch5's 6 curves on the model's edges kept as fixed reference geometry: no single edge of the replay follows each of them (as before the fix; the sketch is parametric) |
| placements correct, visibility | 1 / 1, 1 / 1 (one component, one body; 6 sketches hidden as in the file) | |
| features verified at the file's state within 1e-6 | 9 / 10 | C-Pattern1 at 1.6e-6 (as before the fix) |

## A hook whose cut tools the design lost, its first sketch drawn with lines twice (mitcad#4069)

A hook of 24 items (the ninth link of the sketch-dims chain): the coverage
run of 8.12.2026 had 20 parametric, 1 partial (Sketch1), 2 fallback
(Combine1, Combine2), the stored bodies replacing the replay's.

- Combine1 and Combine2 cut with tools whose making items were deleted
  from the design; the file keeps the tools in its `.smb` blob under the
  recipes' names. They come in as base features of those copies and cuts
  that consume them (`docs/f3d-history.md`, *Combine tools the design no
  longer has, by their stored copies*), verified at 2e-7 of the file's
  states.
- Sketch1 comes in partial, as before, with its line distance and
  diameter inactive. With them active the solve moves a line's end 4 µm.
  An offset and a diameter hold the line tangent to an arc, a double root
  that the file's numbers miss by 1e-6 mm. The move is within the import's
  tolerance, but the regions the solve bounds are not the file's numbers'
  (`linked::regions_kept`), for two reasons:
  - The sketch draws a line twice (two lines along one another between
    points of their own). The file's numbers put them 1e-14 mm apart and the
    solve 1.4e-5 mm, so which of the two bounds a region turns on the last
    digits. The check now takes a curve drawn twice once (`drawn_twice`,
    within 1e-4 mm) and compares the regions region for region
    (`regions_alike`); that is no change of material.
  - A circle that the dimensions put on a line (no constraint) touches it in
    the file's numbers and lies micrometres off it in the solve, so the
    regions above and below it become one. That is a change: tried, a
    branch that took such a solve as the file's made this design's Sketch1
    parametric. But a sibling design holding the same component extruded
    it into a body of 32 faces where the file's has 40, and its next
    extrusion's faces missed the file's, so the check keeps rejecting it.
    What would make Sketch1 parametric is a solve that keeps the circle on
    the line, which the file's constraints do not ask for.
- The decoded profiles of extrusions on a solved sketch can select slivers
  between twice-drawn lines: with them an extrusion joins its two halves,
  without them it gives two solids or a wall 1.4e-5 mm thin beside its
  region. The decoded set comes as it is and then without its slivers
  (`RegionSet::variants`), both read; the history picks.

Base Feature1 stays skipped: it holds no body (the history's state for it
has none), so nothing is built for it.

| Group (the design, 24 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 22 / 23 (1 partial, 0 fallback) | Sketch1 partial (2 dimensions inactive, see above); Base Feature1 skipped: an empty base feature |
| feature inputs read | 18 / 19 (1 inferred, 0 fallback) | Plane1's plane inferred (as before the fix) |
| sketches imported, on the right plane | 4 / 4, 4 / 4 | Sketch1 on a fixed plane: the file's own plane reference is lost (a reconstructed plane), and no body exists before it |
| final body | volume -0.0021 %, 161 faces against 150 | more faces than the file's; every item's state matches the file's within the tolerance |
| placements, visibility | 1 / 1, 1 / 1 | |

## The hook design: Sketch1's solve and the faces after Sweep1 (mitcad#4168)

The same hook (24 items; dev before: 22 parametric, 1 partial, 0
fallback, 1 skipped, the final body 161 faces against the file's 150).
Worked on in the import lab, with traces added for it: the faces of the
bodies before each item, the replay's and the file's (`faces before it`),
and where they differ, the replay's faces the file's state has not, with
names and boxes (`Importer::trace_face_difference`).

- **The first item with more faces is Sweep1** (60 against 58 before
  Mirror1). Its two extra faces are a strip of its end cap, 2.44 mm long
  and 19.5 µm wide (0.047 mm²), and a piece of 1.8e-7 mm² of the face its
  arc of radius 11 sweeps. The profile lies on Plane2, a plane tangent to
  Extrude1's cylinder of radius 8 (the plane at z = 41, the cylinder's top
  at 33 + 8.000000001): the cap touches the cylinder along one line. The
  join keeps the zone where the cap lies within about 6e-6 mm of the
  cylinder as a face of its own (√(2 · 8 · 5.9e-6) = 0.0097 mm, the strip's
  half width); the file's body has no face there. Mirror1 copies the strip
  and the piece (80 faces against 73 after it), and the roundings after it
  make more faces on them (154 against 143 before the last one). Not changed here: the
  profile already lies on its plane within 1e-9 mm (a stored frame
  5.9e-6 mm below the plane was tried on the plane: the same strip), so
  the strip comes from the join's tolerance on a tangent contact (the
  sweep's own tolerance), not from the replay's numbers.
- **Sketch1** stays partial. Two touches the file's sizes hold without a
  constraint:
  - the circle of radius 5 on the line x = 21.5 (it parts the regions
    of 42.77 and 44.87 mm²): held by a tangent constraint of its own
    (`sketch::touches`) where a solve lost it, it stays on the line
    (8.9e-16 mm in the solved curves);
  - the double root itself: the line 2 mm off the line tangent to the
    arc of radius 10 ends on the end of the concentric arc of radius 8,
    tangent to it there (8.000000196 against 8.000000001 mm), with no
    tangency in the file. The solve leaves the line 9.9e-5 mm inside the
    circle of 8.

  With the touches held, the solved curves still bound other regions than
  the file's numbers near the double root (two regions of 338.39 and
  150.30 mm² where the file's numbers give 452.21, 36.48 and 110.94).
  The check by the solved points (`linked::regions_kept`) did not show
  this: it builds circles with the file's radii and the solved centres;
  the solver's own curves now count too
  (`linked::regions_kept_by_curves`).

| Group (the design, 24 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 22 / 23 (1 partial, 0 fallback) | Sketch1 partial (2 dimensions inactive, the double root, see above); Base Feature1 skipped: an empty base feature |
| feature inputs read | 18 / 19 (1 inferred, 0 fallback) | Plane1's plane inferred (it lies within 1e-3 mm of the file's) |
| sketches imported, on the right plane | 4 / 4, 4 / 4 | |
| final body | volume -0.0021 %, 161 faces against 150 | Sweep1's join keeps a strip of its cap on a tangent contact (+2), copied by Mirror1 and rounded by the fillets after it |
| placements, visibility | 1 / 1, 1 / 1 | |

## A pin's foot rounding grazing the plate's outer edges (mitcad#4162)

The design `12ba73d9` (a pad, after mitcad#4125) imports with every
modelling item parametric, but its base body has 442 faces against the
file's 426, all 16 more from Fillet10 (item 102: 2 mm roundings of the
feet of four pins as tangent chains). Traced with the dressup dump
(`MITCAD_IMPORT_DRESSUPS`, the item's input, its result and the states
before and after it) and OCCT's fillet alone (DRAW `blend`) in the OCCT
lab.

The pins (radius 2.5) stand at the corners of the plate's top face, each
centre 4.5 mm from two of the plate's outer sides less 1.833 µm (the
centre at 123.0000018 against sides at 127.5, in the file's own state).
The rounding's contact circle on the top face (radius 4.5) so runs 1.8 µm
past both outer top edges (their tolerance 1e-4), over 0.008 mm at each.
The file's result has one torus face per pin (63.694 mm²) and the top
face split into the main face and a corner piece of 4.346 mm² that touch
only where the contact circle meets the outer edges (vertices of
tolerance 1e-4; the contact arcs are the exact circle).

OCCT's rounding gives at each pin two torus pieces (15.905 and 47.752 mm²),
three B-spline slivers (0.009, 0.009 and 0.018 mm²) and the corner piece:
six faces more than its input where the file has two. It does so on the
file's own state before the item too (442 faces, valid, the volume within
1e-6 of the file's), so the cause is the kernel, not the replay:
`ChFi3d_Builder::SplitKPart` hatches the contact circle on the top face
with an intersection tolerance of 1e-9, cuts it into two domains at the
two 0.008 mm excursions, makes a torus piece of each, and fills the gaps
by walking (the slivers: two at the start of the pin's circle, which lies
in one excursion, one at the other). On a synthetic block with the pin
exactly 4.5 from the sides, OCCT's result is invalid (the contact circle
left whole inside the top face, touching its outer wire): OCCT has no
topology for a contact touching its face's boundary at a point.

The file's topology needs three changes in OCCT, tried in the lab: the
domains on either side of such an excursion (the line leaving its face
across one edge and coming back across it within the edge's tolerance)
meet at the touch point, on the edge (no slivers); the two pieces meeting
there are one surface (one torus); and the top face's new wire, which then
passes twice through each touch vertex, is split into its two loops
(`TopOpeBRepBuild_Builder::MakeFaces`, the path of the fillet's faces,
does not regularize wires). The first two work; the split faces are still
refused by OCCT's checker on a synthetic block, and on the file's body
the wire regularization refuses the top face's wire. The work is left to
mitcad#4173.

The 79.016 and 301.985 mm² faces at the four inner bosses (axes through
(±55, ±55)), which come in as B-spline surfaces where the file has tori,
are not Fillet10's: they are already so in the replay's base body after
item 101, with the file's face counts. Left to mitcad#4174.

| Group (the base body at Fillet10) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 109 / 109 (as after mitcad#4125) | |
| Fillet10's faces | 442 / 426 | the contact circle grazing the outer edges by 1.8 µm (above; mitcad#4173) |
| tori at the pins' feet | 0 whole / 4 (8 pieces and 12 slivers) | the same |
| tori at the inner bosses | 0 / 8 (B-splines) | an item before item 101 (mitcad#4174) |
| Fillet10's volume against its state | within 6.4e-6 | |


## Tori of a pad's bosses walked as B-splines (mitcad#4174)

The design `12ba73d9` (a pad, after mitcad#4125) has at four bosses of its
base body (axes through (±55, ±55)) two faces each of 79.016 and
301.985 mm² that came in as rational B-spline surfaces (degrees 2 and 10,
closed along the rim) where the file's states have tori (radii 10.758 and
1, 5.101 and 5). The face counts and volumes agree, so the face-count trace
did not find them.

Traced with the dressup dump (`MITCAD_IMPORT_DRESSUPS`,
`MITCAD_IMPORT_DRESSUPS_ITEMS` naming items 62 to 101), each dumped body's
faces about the bosses listed by surface type and area against the
history's stored bodies:

- The boss at (55, -55) is made by its own features (a cylinder of radius
  10, 4 high, on the base's top at z = -15.4); C-Pattern4 (item 101) then
  copies it with its roundings to the other three corners, so all four are
  as the first.
- The first item whose result has a B-spline there is Fillet8 (item 98):
  its rim rounded with 5, more than the boss is high. The ball touches the
  top and rolls on the boss's foot edge; its centres lie on a circle about
  the boss's axis (radius 10 - sqrt(24) = 5.101 at z = -16.4) and the
  rounding is a torus, which the file has (345.121 mm², the boss's side
  consumed). The replay's face is the same face as a B-spline.
- Fillet9 (item 99), the boss's foot rounded with 1 between that rounding
  and the base's top, splits it into the 301.985 and 79.016 mm² faces; on
  the file's own state before it (the torus), its rounding is a B-spline
  too.

Both happen on the file's own stored bodies (OCCT's `blend` on the states
before items 98 and 99: valid, the file's face counts and volumes, B-spline
surfaces), so the cause is the kernel, not the replay: OCCT's analytic
fillets are a plane with a cylinder or a cone (and two coaxial cylinders or
cones, port patch 0500); a ball rolling on an edge, and a plane with a
torus, are walked and stored as their approximation. Port patch 4174 makes
a closed constant rounding along a circle, walked in one piece that lies on
a torus about the circle's axis, that torus (third_party/vcpkg-ports,
`ChFi3d_WalkedTorusAboutAxis`). With it, on the file's states, Fillet8
gives the torus of 345.121 mm², Fillet9 the tori of 301.985 and
79.016 mm², and Fillet9 on Fillet8's own result the same, each valid with
the file's face count and volume. Its test: geometry.port.4174 (a boss 4 high
on a plate, its rim rounded with 5 and 4.5, then its foot with 1: tori of the
exact radii and volumes).

The whole import, run with the OCCT lab's build of the port chain with and
without the patch (the same mitcad-cli, only the patch differing): Fillet8
and Fillet9 come out as the file's tori, and after C-Pattern4 the replay's
base body has the eight tori at the four bosses where it had eight
B-splines; 109 of 115 items parametric, 0 partial, 0 fallback, 6 skipped,
Body54 +0.0070 % of its stored volume, as before. With that build the base
body ends with the file's 426 faces with and without the patch: the 16
faces more of Fillet10 (mitcad#4162, mitcad#4173) depend on the build (its
contact grazing the plate's edges by 1.8 µm), so they are not this item's.

| Group (the bosses of the base body) | Achieved / target | Cause of the gap |
|---|---|---|
| tori at the bosses after item 101 (two per boss) | 8 / 8 with port patch 4174 (0 / 8 without it) | the kernel's walked roundings (above) |
| Fillet8 and Fillet9 (the replay and the file's states) | tori, valid, the file's face counts and volumes | |
| items parametric (no fallback, no partial) | 109 / 109, unchanged | |
| base body's faces at the end | 426 / 426 with the lab's build, with and without the patch | Fillet10's extra faces depend on the build (mitcad#4162, mitcad#4173) |

## A rim's rounding round a rib's tip tighter than the ball (mitcad#4255)

`4365a039` item 12 (Fillet5, radius 2, tangent chain), the furniture foot
of mitcad#4232. Traced on the import's dressup dump of the item (the
replay's body before and after it and the file's states 7 and 8) with a
probe run by hand.

- **The body.** A ring (bore 11.25, outside 14.25, its floor the plane
  z = 0). A rib stands on the bore's wall: its tip a cylinder of 0.5
  about (0, 11.25), its foot rounded on both sides with 0.5 (item 10:
  cylinders about (±0.8459, 10.7167), concave seen from the bore). The
  item rounds the floor's edge with the bore wall all round: the bore's
  two arcs (52.1 and 16.8 long), the foot roundings' arcs (0.544 each)
  and the tip's arc (1.008), one tangent loop, every edge square and
  convex.
- **What the ball does.** Along the bore the ball (its centre 2 above the
  floor, 13.25 from the axis) makes a torus, along each foot rounding a
  torus of major radius 2.5 about the foot's axis. The tip's arc (0.5)
  is tighter than the ball: no ball of 2 touches it and the floor. The two
  foot tori's centre circles cross at C = (0, 13.0692, 2), where the ball
  touches both foot roundings and the floor (at A = (0, 13.0692, 0)).
- **The file's construction.** The foot tori run on to A, cut along a
  curve from A to the end of the tip's arc 2 above the floor
  (±0.4230, 10.9833, 2). One face closes the tip: a cubic B-spline (6 by
  12 poles, cubic in both directions, its sections C1 Hermite pieces),
  from the point A to the tip cylinder's line 2 above the floor (a
  circle's arc), tangent to the floor at A, to the tip cylinder along its
  arc and to both tori along their cuts (normals within 0.07°): a
  four-sided patch, one side a point. The cut on each torus is neither a
  cross-section of it, nor a plane section, nor a geodesic (its geodesic
  curvature 0.05 to 0.30), nor a straight line in the torus's parameters;
  the patch's middle section (the plane x = 0) is no conic (0.0072 mm off
  the best one, its shoulder at 0.373 against a circle's 0.414). Its
  definition, a fill between boundaries the file's kernel chooses, is not
  in the file.
- **MitCad's (OCCT's) construction.** The same topology: the foot tori
  cut from A to the same two points, one patch (a B-spline of degree 9 by
  5, 18 by 18 poles) from A to the tip cylinder's arc. The tori's cuts are
  the straight lines in the torus's parameters between those points; the
  patch's middle section is nearly the ellipse's quarter (shoulder 0.417).

On the replay's body before the item (the file's state 7 within
3.8e-6): valid, the file's 17 faces, the change of volume -63.332 against
the file's -63.351 mm³ by the analysis library's integrals (the import's
measures put the body 1.5e-5 off the file's and take the item as
verified). Face by face: the floor, the bore's torus and walls, the rib's
walls as the file's (0.0000 mm); the foot tori up to 0.0058 mm past the
file's cut; the tip's patch up to 0.0505 mm from the file's and the file's
up to 0.0511 mm from it (at the middle, 0.6 above the floor, the file's
patch lies further in). That patch is the 0.047 mm by which the body at
item 14 (Fillet8, failed in the file) is off the file's state 9, and so
the base feature there.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `4365a039` 12 Fillet5 | 1 / 1 parametric, verified by its measures; new faces 8 / 9 within 0.01 mm of the file's | the tip's patch 0.05 mm off: both kernels close the tip with a tangent four-sided patch between the same boundaries, the file's fill and its cuts on the foot tori follow a rule not in the file |
| `4365a039` 14 Fillet8 (failed in the file) | skipped; a base feature brings the body to the file's state 9 | the replay's body 0.047 mm off it (the tip's patch, item 12) |
| `4365a039` 19 Fillet10 | parametric, its edges inferred (they name the base feature's faces) | the base feature at item 14 |

Not solved then. Making item 12's tip the file's within 0.01 mm needs the
file's rule for the patch (where it cuts the foot tori, how it fills
between them); fitting one sample would be a substitute construction.
The dump (the four bodies) is the case for it.

**The rule (mitcad#4255, second round).** The file's patch is a rolling
ball's surface: every section of it across (fixed v, a curve from one
torus's cut to the other's) is an arc of radius 0.500 (within 6e-4, the
poles as printed to 1e-4), and its centre lies on the plane x = 0, 1.500
from both foot tori's centre circles (within 6e-4). The tori's cuts are
that ball's contact lines on them: at every point traced on a cut, the
torus's normal passes through the plane x = 0 at 0.4996 to 0.5021 from the
point (the print's four decimals). So the file rounds the crease between
the two foot tori with the tip's own radius: a ball of 0.5 rolling between them, inside both tubes
(its centre 2 - 0.5 from their centre circles), from A, where the tori
touch the floor and each other (its section a point), up to the tip's
circle 2 above the floor, where the ball is the tip cylinder's own section
and touches the tori where they meet the foot cylinders. Nothing of it is
fitted: the radius is the tip's, the ends are where the tori touch and
where the tip's circle meets them.

OCCT's fillet now builds it so (port patch 4255, `ChFi3d_TipBall` in the
reprocessing of twisted pieces, where the pieces beside the tip are tori
and the tip's contact runs round a cylinder tighter than the ball): the
ball's centres solved between the two tori, its sections' arcs, and the
tori ended on its contact lines. Tests: geometry.port.4255 (the ring and
rib in OCCT alone: the piece over the tip on the ball's surface, its and
the tori's areas and the volume the rounding takes the file's) and the
design's row in `tools/cli/f3d-designs/` (`4365a039`: every item
parametric but the two roundings that failed in the file, no base
feature, item 12's state the file's).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `4365a039` 12 Fillet5 | 1 / 1 parametric, verified; the tip's piece 1.578 and the foot tori 2.433 each, as the file's state 8 | none |
| `4365a039` 14 Fillet8 (failed in the file) | skipped, no base feature | none |
| `4365a039` 19 Fillet10 | parametric, verified; its edge 1 / 1 read since mitcad#6120 | none (before: below) |

Item 19's edge was still inferred from the history after that, for a cause
of its own: it is the closed edge the chamfer (item 17) leaves on the outer
wall, which the file's body starts and ends at (0, -14.25, 28.000) and the
replay's at (-14.25, 0, 19.464): the same loop, 96.581 and 96.585 long, no
circle and no ellipse. The lookup knew it by its middle point only, which
lies elsewhere on the loop. Such an edge is matched as a loop now, whatever
its start (mitcad#6120; f3d-history.md, the list of how the import finds a
fillet's or chamfer's edge). Tests: `refs::closed_loops::tests` and the
design's row, which has no inferred item.

The patch also moves another design's roundings onto the file's states: in
the floor-loop design of mitcad#4960 (`cli.f3d_floor_loop_design`) the
body of Fillet35 and Fillet36 and its circular pattern (31 bodies) were
0.024 mm off the file's states 469 and 491, with small spline corner faces
only in the replay (1.749 and 1.794 mm²). With the patch they are the
states' within the tolerance (0.0006 mm from the stored bodies at the
end). So Fillet44's retry on state 491 finds nothing to bring: every body
is kept, none replaced, and it is not tried again. The test's "no exact
retry" check now fails only on a retry that replaced a body.

## A wall's edge chamfered across the wedges of earlier bevels (mitcad#4224)

A lamp holder's grid (`ebd77010`, a design under `MITCAD_F3D_BACKUP`; item
22, Chamfer3) bevels 2 the twelve edges of a thin wall's slanted end with
its sides, its top and its bottom. Along each side the end's edge is one
straight line, but in two stretches the end is gone: the wall is 2 thick
there, and the earlier bevels of two pockets' rims (Chamfer1, Chamfer2, 2
as well) reach the side, which meets their faces in 45 degree wedges on
the same line. The file selects those wedges' edges too, and its bevel is
one plane along the whole line, cutting the earlier bevels' faces; their
faces are square to it, so the bevel crosses each 1.414 from the wedge's
edge (2 on the side).

The geometry kernel failed the twelve edges ("the corner's computation
gives no result"): along a wedge each piece's bevel meets the wedge's face
parallel to the line and can end nowhere. Without the wedges' edges it
ended the side's bevels in corners of their own, the long bevel faces
1.18 mm off the file's, and the item fell back.

MitCad's chamfer now finds such straight runs (`geometry/src/
straight_run_dressup.hpp`): selected straight edges of one equal-distance
set end to end on one line on one plane S, the first and last (and any
others) between S and pieces of one plane P, at least one a convex wedge
between S and another plane narrower than the corner between S and P, each
end a vertex of three faces where the line leaves the body through a plane
and not all three edges are bevelled. The other selected edges are
bevelled by the chamfer itself; then the end's bevel section, swept along
the whole line and cut off past the end planes, is cut away. On the dressup
dump's input of Chamfer3 the twelve edges give the file's state (69 faces,
-762.396524 mm³ against the file's -762.396524). Tests:
geometry.chamfer_straight_run (a block whose pocket's rim bevel reaches its
side, failing before with the kernel's error) and
cli.f3d_straight_run_chamfer (the design by its content id).

## The hook design: a sweep's cap tangent to a rod the replay leaves 5.9 µm through it (mitcad#4392)

The hook of mitcad#4168 (`99ef321f`) ended with 160 or 161 faces against
the file's 150. The first item with more faces is Sweep1 (60 against 58):
a strip of its start cap 2.44 mm long and 0.0195 mm wide and a sliver of
1.8e-7 mm² of the side its arc of radius 11 sweeps. Traced in the import
lab with the boolean dump (`MITCAD_BOOLEAN_DUMP`) and the history's bodies
(`MITCAD_IMPORT_DRESSUPS_ITEMS`), the join run again in DRAW:

- **The join on the file's own body has no strip.** Sweep1's tool joined
  with the file's stored body before it (after Fillet2) gives the file's
  58 faces; joined with the replay's body it gives 60, the strip and the
  sliver. The cause is the replay's numbers, not the join.
- **The first deviation is Extrude1 (item 2).** Its rod's arcs of radius 8
  and 10 lie about (0, 0, 33.0000115606) with radii 7.9999943516 and
  9.9999943516, where the file's lie about (0, 0, 33) with 8.0000000009 and
  10.0000000001; the other arcs of its profile are 1 to 1.5 µm off too.
  They come from Sketch1, which stays partial (its double root,
  mitcad#4168): its solve puts the concentric arcs' centre 11.6 µm high.
  The rod's top so lies at 41.0000059122, 5.9 µm above Plane2 (z = 41),
  where the file's touches it within 1e-9 mm.
- **What the join does with it.** The cap (a plane, tolerance 1e-7) and
  the rod (a cylinder, 1e-7) overlap by 5.9 µm, more than their
  tolerances: OCCT's section of the two is two lines √(2 · 8 · 5.9e-6) =
  0.0097 mm either side of the top line, and the exact join keeps the cap
  between them as a face of its own (and where the arc of radius 11 crosses
  them, a sliver of its side). With a fuzzy value of 1e-5 the same join
  gives the file's 58 faces.

MitCad's join within the import's tolerance (mitcad#298, mitcad#224) now
looks for such contacts: a face of the tool and a face of a target that
touch along a line (a plane and a cylinder whose axis runs parallel to it,
or two cylinders with parallel axes), apart or overlapping there by more
than their tolerances but no more than the tolerance
(`tangent_contact_gap`, `geometry/src/boolean.cpp`). Where the exact join
has one, it is made again with the smallest fuzzy value from that gap on
that gives a valid result of all its faces, and taken where it has the
same pieces with fewer faces; else the exact join stands. Tests:
geometry.tangent_cap_join (a sweep from a profile like the design's on a
plane a rod of radius 8 pokes 5.9 µm through: the exact join keeps the
strip, the join within 0.01 mm has the faces of the join with the rod
exactly tangent) and cli.f3d_tangent_cap_join (the design by its content
id: Sweep1 verified, the body with the file's 150 faces).

With the strip gone the body after Mirror1 still had 75 faces against the
file's 73: the sides the profile's arcs of radius 11 and 12 sweep along
the path's arc of radius 5 about the x axis are spindle tori (the circles'
centres 5 from the axis), which OCCT builds as surfaces of revolution;
Mirror1's copy meets each along the mirror plane x = 0 on the same torus,
and the file has one face there (219.906 and 245.871 mm², two halves of
109.953 and 122.935 mm² each in the replay). The face merges after a
boolean (OCCT's, and `join_same_surfaces` of planes, cylinders, cones,
spheres and tori) know no surface of revolution. After a boolean of a
whole body, where two faces on surfaces of revolution meet along an edge,
the faces on spindle tori are now put on their tori (`spindle_tori`,
mitcad#4048), joined there, and put back on surfaces of revolution of the
same parameters (`spindle_revolutions`): left on the torus, the body's
measured deviation from the file's came out 1 mm, as OCCT's projection of
a point onto a spindle torus misses the nearest point of its outer part.
Test: geometry.spindle_halves_join (a region under an arc of radius 11
about a centre 5 from the x axis, turned 90 degrees, joined with its
mirror image: one face on a surface of revolution where the exact merge
left two).

The import lab on the design, before (the 0.87.0 release) and after:

| Group (the design, 24 items) | Before | After / target | Cause of the gap |
|---|---|---|---|
| items parametric (no fallback, no partial) | 22 / 23 | 22 / 23 (1 partial, 0 fallback) | Sketch1 partial (mitcad#4168, its double root); Base Feature1 skipped: an empty base feature |
| feature inputs read | 18 / 19 (1 inferred) | 18 / 19 (1 inferred, 0 fallback) | Plane1's plane inferred (within 1e-3 mm of the file's) |
| sketches imported, on the right plane | 4 / 4, 4 / 4 | 4 / 4, 4 / 4 | |
| faces before each item from Sweep1 on | 60 / 58 at Mirror1, 143 + 10 at the last | the file's at every item (58 at Mirror1, 143 at the last) | |
| final body | 160 / 150 faces, volume -0.0021 %, deviation 0.0020 mm, replay differs | 150 / 150 faces, volume -0.0021 %, deviation 0.0020 mm, replay matches | |
| placements, visibility | 1 / 1, 1 / 1 | 1 / 1, 1 / 1 | |

Sketch1 itself stayed partial then (mitcad#4168). Since mitcad#4391 (next
section) it is parametric, its rod exact, and the strip does not arise;
the body then had 152 faces, the two halves of Mirror1's spindle tori
apart (mitcad#4831), which the merge above joins. The join along a
tangent line stays for contacts that earlier items leave micrometres off.

## The hook's Sketch1: the file's regions and its double roots (mitcad#4391)

The hook of mitcad#4168 (`99ef321f`, and its copy in the assembly
`5ef2dbd5`). Sketch1 was partial (its line distance and diameter
inactive). Traced in the import lab with the curves of the regions a
solve changes, the file's and the solve's (`linked::regions_kept_by_curves`).

- **The solve was not what changed the regions.** With the touches held,
  the solved line ends on the arc of radius 8 tangentially (2.5e-12 mm),
  as the file means. The regions the check took for the file's numbers
  were wrong: the arcs' centre is held on a vertical construction line 8
  to 10 mm above it, and the check took a point held on a line to the
  nearest point between the line's ends, so the centre moved 8 mm up, the
  arc of radius 8 bulged across the arc of radius 10, and the "file's"
  regions were 452.21, 36.48 and 110.94 mm² (the last above both arcs).
  The solver holds a point on a line's extension and on an arc's full
  circle (`Constraint::PointOnCurve`). The check now does the same
  (`linked::on_carrier`). The file's regions are then the solve's (338.39
  and 150.30 mm²).
- **The double roots.** The file's numbers end two lines on the arc of
  radius 8 where they touch its circle, with no tangency (the line 2 mm
  off the line tangent to the arc of 10). One ends 4.27e-3 mm short of
  its touch, the arc's end 1.3e-6 mm off the line's end. A solve meets
  such a join only as a double root: nearly singular there, it moved the
  rest of the sketch by up to 4e-4 mm (the arcs' centre 2.5e-4 mm) while
  it took the line's end to the touch. In the assembly, a cut whose tool
  touches an arc of radius 5 of the hook's extrusion in the file then left
  slivers of 0.02 mm² of that arc's face (40 faces where the file has 32),
  and two later items needed the retry on the file's state. The smooth
  joins the file's numbers hold (two curves sharing an end, or a line's
  end held on a circle it touches) are now held as tangencies at that
  point from the first solve on (`sketch::touches::joins`): plain roots,
  and the solve moves only the joins' points (3.99e-3 mm, the line's end
  to its touch). Curves an offset or a pattern of the sketch computes are
  left out (a tangency to an offset of a spline is none the solver
  holds); a join to a projection of a model edge is held. Leaving those
  out as well put the assembly's Fillet27 (#87, the hook's rounding next
  to its chamfers) through the retry on the file's state: its first
  definition ran past its share (20 s, 60 s in a debug build), where it
  takes 3.7 s with them held.
- **A line's end held on a circle it touches.** On the arc of radius 5,
  a line tangent to it within 7e-12 mm has its start held on it 2.9e-5 mm
  before the touch, the same join at the circle's other side 4.4e-7 mm.
  The regions' arrangement merges points within 1e-5 mm, so in the file's
  numbers the first line bounded no region and the second did. The check
  now takes such an end to the touch (`linked::touch_of_end`), as a solve
  that holds the join puts it.
- **The order of the touches.** Each level-0 variant is now tried again
  with the touches it lost right after it fails, before the next variant:
  a variant with the reference curves free otherwise kept the regions
  first and moved an arc 1.2e-5 mm.

Tests: `linked::carrier_4391_tests` (a centre held on a construction
line's extension, the double root's region check on a synthetic hook, a
line's end held on a circle near its touch), `sketch::touches` (the
joins), and the rows of `99ef321f` (#1 parametric) and `5ef2dbd5`
(#17 parametric) in `tools/cli/f3d-designs/`.

| Group (the hook, 24 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 23 / 23 (0 partial, 0 fallback; the empty base feature skipped) | |
| Sketch1's dimensions active | all (was: line distance and diameter inactive) | |
| feature inputs read | 18 / 19 (1 inferred) | Plane1's plane inferred, as before |
| sketches imported, on the right plane | 4 / 4, 4 / 4 | |
| retries on the file's state | 0 | |
| final body | volume -0.0025 %, 152 faces against the file's 150 (161 before) | Sweep1's strip on a tangent contact (mitcad#4168) |

| Group (the assembly `5ef2dbd5`, 98 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 92 / 92 (dev: 91 and 1 partial) | |
| retries on the file's state | 0 (as on dev) | |
| feature inputs read | one fewer than on dev: Fillet24 (#95) inferred | by its edges' names its rounding changes the body by 19.07 mm³ against the file's -0.60 (one new face 0.37 mm off, where the bodies before lie 0.038 mm off the file's); left to a follow-up (mitcad#4469) |

## The pins' foot roundings touching the plate's outer edges (mitcad#4173)

The three changes that mitcad#4162's section (a pin's foot rounding
grazing the plate's outer edges) names are made in OCCT (port patch 4173; the patch's header and `opencascade-patch-tests.md`, section 4173,
give the details): the contact circle that runs past an edge within its
tolerance is hatched to a touch point on the edge, and so is one exactly
tangent to it or staying inside by less than the tolerance; the two pieces
meeting at the touch are one blend face (one torus); and the face's new
wire, passing twice through each touch vertex, is split into the main face
and the corner piece. Three faults of the first try (in mitcad#4162) had
these causes:

- the regularization's faulty connexity: the edge's two point
  interferences at the touch (one piece leaving, the next entering) came in
  the order in which the edge's splitting paired the wrong ends, and the
  piece of the outer edge between the touch and its vertex was lost;
- the checker's self-intersecting wires: the contact arc kept a tolerance
  of 1e-7, while it meets the outer edge at a tangent and lies off it by
  about 4.5e-7 over the 4 µm between the touch vertex and the crossing the
  checker finds (the file's arcs have 1e-4); the final SameParameter reset
  any larger tolerance;
- the open shell: the plate's side faces had no interference of the
  blend, were kept as they were and held the outer edge whole, while the
  top face had it in two pieces.

In the OCCT lab, OCCT's rounding (DRAW `blend`, 2 mm) on the file's own
state before Fillet10 gives:

| Run | Faces | Tori | Volume | Valid |
|---|---|---|---|---|
| the state before the item | 418 | 8 | 441124 | yes |
| one pin's foot | 420 | 9 | 441108 | yes |
| the four pins' feet (the item) | 426 | 12 | 441060 | yes |
| the file's own result | 426 | 12 | 441060 | yes |

The bundle check's import of the design then showed what the file's state
does not: the replay builds the plate's outer edges exactly (tolerance
1e-7, against the file's 1e-4), and the contact's 1.8e-6 past them was a
crossing there, so Fillet10 still made torus pieces and slivers. The touch
now holds within the larger of the edge's tolerance and the rounding's own
3d tolerance (1e-4 by default), to which its contact is computed; the edge's
pieces ending at the touch vertex, which lies that far off their line, get
that tolerance too (new edges of the result; the checker took them and the
contact arc for self-intersecting wires).

The same import showed a gap before Fillet10, not this item's: the base's
body before it has 402 faces against the file's 418 and 30.90 mm3 more.
C-Pattern3 (item 85) is taken without Fillet4's roundings (item 84) on its
three copies: twelve 2 mm roundings of 3 mm vertical edges at the plate's
outer sides, each 2.5752 mm3 (2^2 (1 - pi/4) 3), are missing. The history
check accepts the pattern without them, since they are 7e-5 of the volume
within its relative 1e-3, and the pattern that repeats them is never tried.
The suppressed Fillet11 (item 104) no longer finds its edges either (6
items skipped instead of mitcad#4162's 5). Both were so without this patch
too: the whole import in mitcad#4174's notes has the same counts and
+0.0070 %. There Fillet10's 16 slivers and pieces made up for those 16
missing faces, and the base came to the file's 426 faces by chance.
Left to mitcad#4274.

Since then (dev of 11.12.2026, without this patch) C-Pattern3 repeats
Fillet4 on its copies and the base has the file's volume, 441060.148 mm3,
but 438 faces: 414 before Fillet10 and its 24. The four faces still short
of the file's 418 are the raised square's corner bands of radius 10 (0.1
high, from z -16 to -15.9): each is split in two in the file where the end
of a diagonal slot (radius 1.5, internally tangent to the band at 45
degrees) touches it, and comes in whole in the replay (a face census of
this branch's dressup dump and of mitcad#4162's replay, which had them
split). Rounding those corners again in the OCCT lab gives the whole bands
(and an invalid shape) with and without this patch, so they are not
Fillet10's or this patch's. The suppressed Fillet11 still finds no edge
between the faces it names, also without the patch. With the patch the
base comes to 422 faces at the file's volume (bundle-dev-770's check).
Left to mitcad#4363.

In the OCCT lab on the replay's own bodies (the dressup dump of items 101
and 102 of this branch's import):

| Run | Faces | Tori at the pins | Valid | Against the file's result |
|---|---|---|---|---|
| the replay's body before Fillet10 | 402 | | yes | 30.90 mm3 more (the twelve roundings) |
| Fillet10 on it, before (the import's result) | 426 | 8 pieces | yes | the same 30.90 mm3 |
| Fillet10 on it, with the patch | 410 | 4 | yes | the same 30.90 mm3, nothing else |
| Fillet10 on mitcad#4162's replay body (418 faces) | 426 | 4 | yes | none |

| Group (the base body at Fillet10) | Achieved / target | Cause of the gap |
|---|---|---|
| Fillet10's faces on the file's state | +8 / +8 (426 / 426) | |
| Fillet10's faces on the replay's body | +8 / +8 (410, from 402) | |
| tori at the pins' feet | 4 / 4 (one per pin) | |
| corner pieces of the top face | 4 / 4 | |
| the base before Fillet10 | 414 / 418 faces, the file's volume | the four corner bands of radius 10 not split where the slots' ends touch them (not this patch's) |
| Fillet11 (suppressed) with its definition | 0 / 1 | no edge between the faces it names (also without the patch) |
| tori at the inner bosses in the replay | 8 / 8 with mitcad#4174 | |

The design's test (`cli.f3d_pin_foot_rounding`, the design found by its
content id under `MITCAD_F3D_BACKUP`) asks the import for Fillet10
verified, the summary as it is (109 parametric, 6 skipped) and the base
with 422 faces and the file's 441060.15 mm3 (Fillet10's 8 faces on the
replay's 414); mitcad#4363 sets them to the file's 426 faces and 110
parametric.

## The hook's last 20 mm³: a rounding whose contact crosses a crease (mitcad#4452)

The hook of two bodies (`36f79fb9`, a design under `MITCAD_F3D_BACKUP`;
93 items, all parametric since mitcad#4353 but the three suppressed ones)
still reported its replay as differing from the stored bodies: its second
body 27329.5 mm³ with 129 faces against the file's 27309.5 with 128. The
body the file stores as final is its last history state (the history
blob's last state, 128 faces); the 127-face body in the design's other
blob is the state before Extrude30, which the import does not compare.
Nothing after Fillet45 (#88) and none of the suppressed items makes the
difference: the trace's per-item body measures (`-> its state N (d)`)
stay within 2.6e-6 of the file's states up to Fillet21 and jump to 8.0e-4
at Fillet22 (#59), where they stay to the end.

Fillet22 rounds with 4 a wall's two long edges (41.3) with the bottom and
the top; each is a tangent chain on past a short edge (1.6) with a face
that meets the bottom (the top) in a 2.2 degree crease. The crease meets
the chain at its turn and runs back at 18 degrees to it, so the ball's
contact on the bottom crosses it 12.3 mm before the turn. The file ends the
plain rounding there and rolls on over the creased face: two cylinders of
4 per edge, their axes 0.7 degrees apart, meeting on one curve.

`mitcad-rounding-specs` on the dressup dump (`MITCAD_IMPORT_DRESSUPS_ITEMS=59`,
`--new-faces` both ways between the replay's result and the file's state
after the item): the only faces apart are the two cylinders and the bottom
(top) beside them, at the joint. The geometry kernel's plain piece runs on
to 12.3 mm before the turn, its piece over the creased face starts 12.8 mm
before it; the file's meet at about 12.5. The kernel's new faces are
2164.7 mm² against the file's 2158.7, every one on the file's faces within
0.01 mm, and the slack their edges leave in the measure of the change is
57 mm³ against the file's 1.0: the joint is bridged by the edges'
tolerance. The item removes 280.0 mm³ against the file's 300.3; the kernel
gives the same on the file's own state before the item (280.1 mm³, the
dump's state with its edges placed by `--names-from`), so the cause is the
kernel's joint, not an earlier item. The slack covered the 20.3 mm³ and
the faces agreed, so the item was taken (8.0e-4 is within the import's
volume tolerance), and the import's final comparison shows the difference.
The joint in the faces' own measure stands for about 2 mm³ of material a
side; how the rest of the volume comes about at the bridged joint was not
settled.

The face more comes from Extrude25 (#71), a cut through the hook's ring:
the ring's inner wall is a cylinder of 10.75 in the file and a B-spline in
the replay already before Fillet22 (the faces on each other within
0.01 mm). The cut's new piece of that wall is an exact cylinder, which
does not merge with the B-spline, so the replay has two faces where the
file has one (118 against 117 from that item on).

Both are follow-ups: the kernel's rounding should end the plain piece and
start the piece over the creased face on one curve, as the file does
(mitcad#4460), and the ring's wall should come in as a cylinder
(mitcad#4461); the design's row (`tools/cli/f3d-designs/36f79fb9.txt`)
then can say `replay matches: yes`.

## A pattern taken without its fillets on the copies (mitcad#4274)

In the design `12ba73d9`, C-Pattern3 (item 85) copies a feature together
with Fillet4 (item 84), whose twelve 2 mm roundings of 3 mm vertical edges
lie at the plate's outer sides. The import makes two definitions of the
pattern: its objects without the fillets and chamfers among them, and with
them repeated on the copies. Where the history checks the item, the one
with them is tried last (mitcad#105: on large bodies its roundings take
tens of seconds, and the other often gives the state). In one import the
one without them came within the history's tolerance (relative 1e-3): the
twelve roundings hold 2^2 (1 - pi/4) 3 = 2.5752 mm3 each, 30.90 mm3 in
all, 7e-5 of the body's volume. It was taken, its face count 16 short of
the state's, the one with the roundings never tried, and the gap went on
to the end (the base 410 faces and 441091.05 mm3 against the file's 426
and 441060.15). Dev's later imports of the design took the one with the
roundings (the base at the file's volume, see above); nothing kept them
from taking the other.

A definition that gives its state only approximately already looks for a
closer one before it is taken where its kind can come close by a wrong
reading (an extrusion's regions, a rounding's edges). A pattern or mirror
without its objects' fillets and chamfers on the copies now does so too
where the definition that repeats them comes after it
(`ops::dressed_after`, `seeks_closer_at` in `core/import-replay`): only
those definitions are tried for the closer one (the guesses between them
do not use up the tries), and one that comes closer is taken; none closer,
the first is taken as before. A pattern whose result is the state exactly
(the same faces, within 1e-5) is taken at once, so the long roundings run
only where the copies' faces differ.

| Group (the base body) | Achieved / target | Cause of the gap |
|---|---|---|
| C-Pattern3 with Fillet4 on its copies | 1 / 1 (the test asks for its row's note) | |
| the base's volume at the end | the file's 441060.15 mm3 | |
| the base's faces at the end | 422 / 426 | the raised square's corner bands whole where the file splits them (mitcad#4363) |
| Fillet11 (suppressed) with its definition | 0 / 1 | its edges' names find no edge, a decoder gap (mitcad#4363) |

The design's test also asks for C-Pattern3's row to note its fillets and
chamfers repeated on the copies.

## A slot's end touching a rounded corner's band, and a suppressed fillet after a suppressed cut (mitcad#4363)

In the design `12ba73d9`, the raised square on the base's top (z -16 to
-15.9) has its corners rounded with 10, and a diagonal slot (radius 1.5,
Extrude11, item 88) ends at each corner, its end's circle touching the
corner's arc from inside. The file splits each corner band in two at the
touching line; the replay did too after Extrude11. Traced with the import's
face comparison at each item (`faces before it` and the face counts of each
item's result against its state), the first item whose result had other
counts was **Fillet6** (item 93): four 2 mm roundings of a pocket's
vertical edges near the base's middle, far from the corners. Its result had
354 faces against the state's 358, the four bands each one face holding
both pieces' names. Every later item carried that on (414 before Fillet10
against 418).

The cause is in the dressups, not the cut: the cut leaves the line where the
body touches itself inside the slot's end face as an internal edge, an edge
that also bounds the band's two pieces. Since mitcad#4111 every fillet and
chamfer of a body with such a line worked on a copy with the line left out
of the face that holds it; the fillet's join of faces on one surface
afterwards then found the band's two pieces meeting in an ordinary edge and
joined them, and the line could not go back (it is put back only into
planar faces, along an edge the result still has). OCCT refuses an edge of
more than two faces only where its contours meet one ("only 2 faces", while
it lays them out). The body is now taken apart only where a selected edge
ends at such a line or is one, or OCCT's contours from the selected edges,
laid out as its dressup does without building anything, meet an edge of
more than two faces (`contours_meet_touching_lines`, geometry); any other
dressup works on the body as it is. mitcad#4111's cases (the corner edge
and the floor edges ending at the line) are taken apart as before.
Test: geometry.fillet_touching_slot_end (a plate with a raised square, a
slot's end touching its rounded corner, a rounding of the plate's far
corner: one face more, the band in two pieces).

The suppressed Fillet11 (item 104) rounds the edges between the floor of
the suppressed Extrude16 (item 103) and the slots' sides. Its edge names
give the floor by the name of the face the cut is sunk into (as it is in the
state before it) and the slot's side, which are both in that state but meet
in no edge there: the edge exists only once the cut is made. The decoder
noted such an input as found in no state only where a face of it was missing
(mitcad#4177); where an item of its component suppressed before it (since
the last one with a state) may change bodies, an edge whose faces meet in no
edge is now noted so too, and the import finds it on its replay after the
suppressed cut, by its names (`E{F115:end(...)|F95:side(...)}`, as mitcad#4162's
import had them).

Imported in the import lab (dev of 11.12.2026 with this branch, without port
patch 4173):

| Group (the design) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 110 / 110 (5 skipped: occurrences and an occurrence pattern, which build nothing) | |
| Fillet11 (suppressed) with its definition | 1 / 1 | |
| the base before Fillet10 | 418 / 418 faces, the file's volume | |
| face counts of every base item's result | the file's at every item up to Fillet10 | |
| the base at the end | 442 / 426 faces, the file's 441060.148 mm3 | Fillet10's 24 faces where the file has 8: port patch 4173 (mitcad#4173), which this branch carries; with it 426 (418 and 8, as mitcad#4173's lab result on a body of 418) |

The design's test (`cli.f3d_pin_foot_rounding`) asks for 110 parametric and
5 skipped, the base with 426 faces at the file's volume, and Fillet11's row
suppressed with its definition.

## The hook's joint across a slight crease (mitcad#4460)

Follow-up of mitcad#4452 (the hook of two bodies, content id `36f79fb9`
under `MITCAD_F3D_BACKUP`). Fillet22 (#59) rounds a wall's two long edges
with 4; each chain runs on over a face that meets the bottom (the top) in
a 2.2 degree crease, and the ball's contact crosses that crease 12.3 mm
before the chain's turn. The geometry kernel made two analytic cylinders
per edge (the plain piece and the piece over the creased face) that
overlapped by about half a millimetre and were joined only by their edges'
tolerance (0.53 mm): none of the joint's corners was a vertex. The file
ends the plain piece and starts the next on one curve, the ellipse where
the two cylinders (axes 0.7 degrees apart) cross. Port patch 4460
(`third_party/vcpkg-ports/opencascade/4460-…`, its header and section
4460 of `opencascade-patch-tests.md`) makes that joint.

Measured in the OCCT lab on the file's own state before the item (the
dressup dump's `-before` body, the four edges placed by name), against
the file's state after it:

| Measure | Before the patch | With the patch | The file |
|---|---|---|---|
| faces | 78 | 78 | 78 |
| edges | 192 | 194 | 194 |
| volume (mm3) | 26335.4907 | 26335.4924 | 26335.4924 |
| volume taken (mm3) | 300.33 | 300.33 | 300.33 |
| area (mm2) | 12371.39 (+6.0, 4.9e-4) | rel 2e-11 | 12365.40 |
| loosest edge at the joint | 0.53 mm | 1e-4 | 1e-4 |
| the joints' corners at the file's vertices | | yes | |

The 20 mm3: measured on the result (BRepGProp's volume, the skin checked
closed by measuring the body moved 100 mm along each axis), the item
without the patch already took the file's 300.33 mm3 within 0.002 mm3.
The 280.0 against 300.3 of mitcad#4452 is not a volume of the result but
the import's measure of the change summed over the faces each changed,
which the overlapping, tolerance-bridged faces at the joint distort (the
slack of 57 mm3 their edges left). What differed on the result was the
area (6 mm2 of overlapping faces), the two missing edges and the loose
joint; with the patch all three match the file. Whether the import's
final 27329.5 against 27309.5 mm3 of the second body goes with it (the
import measured 8.0e-4 from Fillet22 on, larger than the 4.9e-4 of area
seen here on the file's state) was not run: the import lab's build of this
branch waited two hours for the lab's build lock and was stopped. That run
(`import-lab.sh run <worktree> import-f3d <the design>`, then the
Fillet22 line's `-> its state` distance and the final comparison) is
what settles the design's row; the extra face of Extrude25 (mitcad#4461)
is apart from it. It was made afterwards (mitcad#4521, below).

## The hook's design with the joint across the crease (mitcad#4521)

Follow-up of mitcad#4460: the design's own import (`36f79fb9`) in the
import lab, on dev with port patch 4460 (publish-dev-818). 93 items: 90
parametric, 3 skipped (the suppressed Fillet11, Fillet42 and Fillet43),
none partial or fallen back; the inputs of the construction axis (#32)
and of an extrusion's profiles (#50) inferred, as before; 61 history
states, all built and 60 items matched to theirs.

| Measure | Before (mitcad#4452) | With patch 4460 |
|---|---|---|
| Fillet22 (#59) against its state | 8.0e-4 | 2.7e-6 |
| the items after it against their states | 8.0e-4 | 2.3e-6 to 1.7e-5 |
| second body, volume | 27329.481 mm3 (+7.3e-4) | 27309.531 mm3 (+2.3e-6) |
| second body, the file's | 27309.469 mm3, 128 faces | the same |
| second body, faces | 129 | 129 |
| first body, volume | -6.0e-6 | -6.0e-6 |
| first body, faces | 76 / 84 | 76 / 84 |

The second body is within 0.001 % of the file's (2.3e-6), so the design's
row now asks for every body within 1e-5 (it asked for 1e-3). The largest
distance of an item from its state after Fillet22 is Fillet36's 1.7e-5
and Fillet40's 1.3e-5 on the first body (each taken after "looking for a
closer definition"), and the bodies end within 6e-6.

The face counts still differ, so the replay is not "matching":

- The second body's face more is Extrude25's (#71): the ring's inner
  wall (mitcad#4461).
- The first body's 76 faces against the file's 84 come from Fillet40
  (#82) and Fillet41 (#83), the same in the import lab's runs before port
  patch 4460. Fillet40 makes 18 new faces where the file has 22 (1040.84
  against 1040.85 mm2, lying on the file's within 0.01 mm), and Fillet41
  adds none where the file adds 4: where the replay has one B-spline face
  of 13.893 mm2, the file has two, of 5.397 and 8.492 mm2, four times over.
  The geometry is the file's; where the faces are split is not
  (mitcad#4542).

The second body's comparison also reports a largest surface distance of
1.6667 mm, the same value before port patch 4460 (with the volume 7.3e-4
off) as with it. Its place and cause were not traced here (mitcad#4542).

## A slot's full round through round posts (mitcad#4489)

In the design `0974db2f` (37 items), a plate has two round posts under it
(radius 2.5, their feet rounded with 0.1, a hole of 1.5 through each), a
slot 1 wide cut across both posts up to the plate. Fillet9 (item 23)
rounds the slot's eight floor edges with 0.5, the slot's half width: the
two walls' roundings meet along the slot's middle. At each post's outside
a rounding ends cut by the foot rounding and then the post's side. The
replay's body before the item is the file's state (the floor edges split
where the post's side starts, 1.035 and 0.102 long, the file's one edge
1.137); the item fell back.

Port patch 4489 mends two faults of that end cut, each seen in the
import's trace (`MITCAD_TRACE_FILLET_WALK`) and on single edges in the
OCCT lab: the blend crosses the circle between the foot rounding and the
side in both mouths of the post, equally far past the arc's ends, and
rounding noise took the far mouth's crossing (the cut across the post,
the rounding 0.37 mm past it); and the contact's point on the foot
rounding came a period off where the foot arc starts at the torus's seam
(the plate's boundary lost the arc, the shell not closed). Every single
floor edge on the replay's body now rounds valid with the exact material
at 0.2, 0.3 and 0.45. Where the far mouth is rounded first (the import's
sequential definitions), the far crossing then lies on the arc and patch
0025's order still takes it (5 ends of them); a change of that order
broke other lab cases and was left out.

The item still falls back. Its own operation, all eight edges at once,
is not valid in OCCT alone, on a synthetic body too: the two walls'
roundings meet along the middle and end at one point on the foot
rounding, and the plate face between them comes out with a wire crossing
itself (in the import "the rounding along an edge and the rounding of
another edge intersect each other"). The definitions that round one set
after another leave the second wall's rounding a plate strip of no width
and end three of the four mouths' roundings up to 0.58 mm past the post's
side (0.6284 mm3 against the file's 0.4451).

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric | 35 / 36 | Fillet9: the full round's two walls meet at one point on the foot rounding (a follow-up of mitcad#4489) |
| skipped | 1 (Component1, item 26) | an occurrence: places occurrences of a component, no geometry |
| modelling inputs read | 26 / 26 (0 inferred) | |

## A rounding refused as twisted, and a corner without its curve, at the default tolerances (mitcad#4481)

The design `98a29231` (its earlier copy `24523ade` has the same items) is
a plate on four round bosses, with a hanger component on a face of it.

**Fillet3 (item 33).** It rounds the plate's underside with 10 along 21
edges in one tangent chain: the edges with the four bosses' feet, which
Chamfer1 (item 31) made conical, and the short edges with the roundings of
3 (Fillet2, item 32) round the plate's outline beside them.

- The first deviation from the file is before the item. The replay's body
  lies 2.3e-3 mm off the file's state 20 and has 207 faces against 206.
  The replay builds each cone with its seam at 180°; the file has the seams
  at the ends of the underside's arcs (304°, 356°, 356° and 56°). So one of
  Fillet2's roundings of 3 crosses a seam and is split in two (10.93 and
  12.91 mm², the file's 23.83 mm²).
- In DRAW (the OCCT lab), each boss's foot rounded on its own, at OCCT's
  default tolerances (`SetParams` 1e-2, 1e-4, 1e-5, 1e-4, 1e-5, 1e-3):
  - On the file's stored state, all four build.
  - On the replay's body, two build and two fail: one contour each,
    refused as a twisted surface (`ChFiDS_TwistedSurface`).
  - The two that fail build when the tolerances are anything but the
    defaults: the approximation tolerances ten times finer, or ten times
    coarser, or `kTight`.
  - So the default walk itself steps back onto the section before it, and
    the kernel takes that for a twist the rounding does not have. The 2 µm
    offset is not the cause.
- All 21 edges at once on the replay's body:
  - At the defaults, two contours are refused as twisted.
  - Walked finer, the result is valid: 974003 mm³ and 228 faces.
  - On the file's state the same selection gives 974001 mm³ and 227 faces;
    the file's own result has 973998 mm³ and 225 faces.
- Before this change, the import spent each definition's 20 s on the
  other ways in `round_edges` and fell back. Its exact retry on state 20
  (`--retry-bodies replace`) built it.
- Now `round_edges` (`geometry/src/dressup.cpp`) builds a contour that the
  defaults refuse as twisted (`Failure_Twisted`) once more, first, walked
  finer (`kFinerWalk`: the approximation tolerances and the deflection ten
  times finer), on a copy of its own. If that fails, the ways after it run
  as before, with the first failure.
- The item is now parametric and verified at state 21 (1.1e-6), with its
  first definition, in 16 s.

**Fillet1 of the hanger (item 54).** It rounds with 3 the edge between the
hanger's side and its bevel of 1 (Chamfer1 of the hanger, item 53). The
bevel ends on the roundings of 3 at a slot's corners in the plate.

- Before, the hanger was built on the plate's stored bodies (Fillet3 fell
  back), and the bevel came in as three faces (within 4.6e-5).
- On the replayed plate the bevel is the file's one face (state 34,
  within 5.4e-6). Then at the defaults the corners at both ends of the edge
  fail: no curve of an edge on a face round the vertex (OCCT's "Failed to
  get p-curve of edge"), and the item fell back.
- In DRAW, on the replay's body:
  - At the defaults and walked finer, both corners fail.
  - At `kTight`, the result is valid with the file's 35755.7 mm³ (51 faces
    against the file's 49).
  - On the file's stored state the corner fails at every setting tried
    ("echec calcul intersection").
- `dress` tries `kTight` only for knife edges and short edges, and this
  edge is neither.
- Now `round_edges` builds a corner that failed so
  (`missing_corner_curve`) once more, first, at `kTight`.
- The item is parametric and verified at state 35 (5.5e-6).

The remaining fallback, **OffsetFaces1 (item 69)**, is a different
operation; its cause is a gap of its own (mitcad#4531):

- The item offsets ten faces of a rib between two pockets by -0.1: its two
  walls, their bevels and the roundings of 3 beside them.
- The file's own states before and after it show what the file's offset
  does:
  - It moves the faces joined smoothly to the chosen ones as well, round
    both pockets: the walls tangent to the chosen roundings, and the faces
    tangent to those in turn.
  - It rebuilds at their own radius the roundings of 0.5 and 2 between the
    moved walls and the top and bottom, which stay.
  - So the volume changes by -226.0 mm³, 0.1 mm over about 2260 mm² of
    walls, and the face count stays 373.
- MitCad's Offset Face cannot do either:
  - Without `tangent_chain`, only the chosen faces move, and each seam
    becomes a step. On the replay its result changes the volume by
    -0.0002 mm³, not even the 135 mm³ of the chosen faces' cells, which
    DRAW cuts.
  - With `tangent_chain`, `detail::tangent_closure` would take in the top
    face through the rim roundings.

Thread1 (item 37) is suppressed in the file through an item it depends on.
It comes in as a placeholder: its threaded face is not found, even with
the suppressed runs before it built (mitcad#4532).

| Group (`98a29231`, 88 items; `24523ade` the same) | Before (coverage run 8.12.2026) | Achieved / target | Cause of the gap |
|---|---|---|---|
| items parametric | 81 | 84 / 85 (3 skipped: two occurrence items, Thread1) | OffsetFaces1 (mitcad#4531) |
| fallback | 2 (Fillet3, OffsetFaces1) | 1 / 0 | OffsetFaces1 (mitcad#4531) |
| Fillet3, Fillet1 verified without a retry | 1 of 2 (Fillet3 fell back; Fillet1 built on the plate's stored bodies) | 2 / 2 | |
| modelling inputs read | 1 inferred and 1 unknown, the same items | 64 / 66 (1 inferred, 1 unknown) | Fillet22's two edges whose names find no edge (taken from the history); Chamfer3's edges found by name, not marked read |
| suppressed items with their definition | 5 of 6 | 5 / 6 | Thread1's face not found (mitcad#4532) |

The narrow tests `cli.f3d_plate_feet_rounding.<content id>`
(`tools/cli/f3d-plate-feet-rounding-test.cmake`, one test per design since mitcad#4838) import the two designs and
ask for:

- Fillet3 and Fillet1 parametric and verified, and OffsetFaces1 since
  mitcad#7740;
- no retry on the file's state;
- nothing falling back or coming in partly.

## The hook's step end the same from either end of the rounding (mitcad#4469)

The assembly `5ef2dbd5` (the hook of mitcad#4168 and #4391). Since its
Sketch1 (#17) became parametric with its smooth joins held tangent
(mitcad#4391), Fillet24 (#95) found its edges from the history's state
(`inferred`): by their names its rounding changed the body by 19.07 mm³
against the file's -0.60, one new face 0.37 mm off the file's.

- **The first deviation is Fillet21 (#92), not #95.** The replay's body
  before #92 with mitcad#4391 and the one without it (dev's then) lie on
  each other within 1e-5 mm, the held tangent joins making some B-spline
  faces a little differently. #92 rounds with 0.3 the slot's outline on both sides (14
  edges, one tangent chain a side), and each chain ends at the file's
  4.3 µm step in the slot's wall, where patch 0951 ends a rounding with a
  quarter of a horn torus (`PerformPivotAtStepEnd`). On the replay's body
  that end came out flat on one side, 0.089 mm off the file's end, and
  #95, which rounds the step's edges, then met a different face there:
  the 0.37 mm.
- **Rounding #95 by its names on the file's own state 65** gives -0.6134
  mm³ against the file's -0.6091: the item is sound; its input was not.
- **The cause: the end's cut by the stepped-back face.** The torus's tube
  radius equals its distance from the axis (both 0.3), so it pinches at
  its axis, and the stepped-back face lies the step's depth (4.26 µm on
  the replay's body) from that axis. The cut was a walking intersection
  (`ChFi3d_ComputeCurves`) of the torus with that face; so close to the
  pinch it found the cut or not by the direction it was asked in. In the
  geometry kernel alone (DRAW) on the two bodies before #92 (the
  branch's and dev's, the same within 1e-5 mm), with the chains' edges in
  the item's order and reversed, #92 changed the volume by -1.964030 mm³
  in the item's order on both bodies, by -1.964100 reversed on dev's and
  by -1.960130 reversed on the branch's, its end at the step there the
  flat one.
- **The fix (port patch 4469):** the cut is computed in its exact form.
  In the torus's frame the face is the plane at w from the axis, so on the
  torus `R (1 + cos v) cos u = w`; the curve is sampled densely towards
  the pinch (a cubic spacing), each point projected on the face, and
  interpolated in 3D and on both surfaces. The end is refused only where
  the old step refused it (the cut's ends off the curve, or the
  interpolation off by more than the tolerance). DRAW: all four runs give
  -1.964030 mm³ with the torus end at both steps. OCCT's own `blend` and `chamfer`
  groups: 670 the same, 37 failing with and without the patch, 47
  skipped, none different; the lab's 285 cases: 2 differ, both shown
  noisy by rerunning the same build (an offset's volume in its last
  digits, a notch's rounding invalid both ways).
- **Test:** `geometry.port.4469` (a block whose wall steps back by 1 to
  20 µm, as built and mirrored, its faces in either order: valid, the
  torus end, the exact material taken). On the plain block the walking
  intersection finds the cut in both directions, so the test does not
  fail without the patch; it guards the exact cut's result.

In the import lab (the branch merged with the current dev, which has
mitcad#4391 with its joins to projections held; with patch 4469):

| group (`5ef2dbd5`) | achieved / target |
|---|---|
| items parametric | 92 / 92 (0 partial, 0 fallback, 6 skipped) |
| #92 Fillet21 verified on the replay's body | yes |
| #95 Fillet24 edges by their names (not inferred), verified | yes (the change of volume the file's exactly) |
| modelling inputs read | 67 / 74 (3 inferred, 4 unknown) |
| Sketch1 (#17) parametric | yes |
| items without a retry on the file's state | 92 / 92 |

The current dev without the patch has #95 inferred (its row and the
mitcad#4391 notes: by its names 19.07 mm³ against the file's -0.60); the
branch differs from it only by the patch. An earlier state of the branch
(mitcad#4391 before its joins to projections were held, on the dev of
then) read #95 without the patch as well, its body before #92 a little
different (Chamfer2, #86: new faces 395.962 mm² against 395.849, the
file's 396.022), and put Fillet27 (#87) through a retry on the file's
state with and without the patch; with the joins to projections held
(mitcad#4391) that retry is gone.

## The hook's rail ends: a rounding's pieces where its contact runs onto the wall (mitcad#4542)

Follow-up of mitcad#4521 (the hook of two bodies, content id `36f79fb9`
under `MITCAD_F3D_BACKUP`). Every item but the three suppressed ones was
parametric and both bodies' volumes were within 1e-5 of the file's, but
the first body had 76 faces against the file's 84: Fillet40 (#82) made
18 new faces where the file has 22, and Fillet41 (#83) none more where
the file has 4 more.

The first body carries a rail along the wall, 2 mm proud of it: its lower
and upper sides are cylinders of 5 whose axis lies 3 mm behind the wall,
its feet roundings of 3 with the wall (Fillet39), its ends planes.
Fillet40 rounds the outline of each end plane with 1.5. Over the arc of 5
the ball's contact on the end plane is a circle of 3.5 about that axis,
which reaches the wall 1.8 mm before the arc ends (at height 5.197 of the
lower side); from there the ball touches the wall instead of the end
plane. Measured in the OCCT lab (DRAW, the dressup dump's bodies with
`MITCAD_IMPORT_DRESSUPS_ITEMS=81,82,83`; `mitcad-rounding-specs` was not
built for this): OCCT's own fillet gives the file's 80 faces after
Fillet40, on the replay's input and on the file's own state before it:
at each of the four corners two faces of one torus, 5.6798 and
1.7532 mm2, meeting on the torus' cross-section through the point where
the contact reaches the wall, as the file has them (5.6798 and 1.7530).
The replay had one face of 7.4329 mm2 there, holding both pieces' names
(`…#0`, `…#1`): the join of faces on one surface after the fillet
(`join_same_surfaces`, mitcad#1261, in `fillet()`'s last step) joined
them. Fillet41 rounds the rail's ends' feet with 3 along those faces: on
the joined face it walks one face (a B-spline of 13.893 mm2) where on the
two it walks two (5.397 and 8.492 mm2), four times over; OCCT on the
file's own state before it gives the file's 84 faces, on the replay's 76
faces 76. The geometry was the same all along (the new faces on the
file's within 0.01 mm, the volumes within 1e-5).

The join now leaves two pieces of a rounding (faces named `…:fillet(…)`)
apart where, at an end of the edge between them, two other faces meet
that do not lie on one surface: the end plane and the wall at Fillet40's
pieces, Fillet41's two B-spline faces at what is left of them after it
(the file keeps those apart too, 3.477 and 0.634 mm2). Elsewhere the join
is as before (`geometry.join_rounding_contact_change`). In the import lab
the first body now has the file's 84 faces (Fillet40 22 new faces, the
file's 22), its volume 6.0e-6 below the file's, its surface within
0.0007 mm of it; 90 items parametric, none falling back, as before.

The second body's surface deviation of 1.6667 mm (its volume within
2.3e-6) is a measuring artefact. The trace now gives each side's farthest
sample: a point of the replay's body at (24.715, -121.190, 15.489), on the
ring's inner wall 1.67 mm in from its end face, on the edge between the
wall's B-spline and the cylinder piece Extrude25 leaves beside it
(mitcad#4461); the file's samples all lie within 0.0024 mm of the
replay's body. The file's own wall, a cylinder of 10.75, is there: points
0.13 mm either side of the sample classify inside and outside the file's
solid, and the replay's body less the file's is 0.064 mm3, none of it at
the ring. But the file's stored face has its curves on the cylinder two
whole turns away from the surface's own range of angles (its u from
-4 pi); the projection onto the face gives the point's angle within the
surface's range (2.30), which the face's classifier puts outside the face,
so the distance falls to the face's edge on the end face, 1.6667 mm away
(the same in DRAW's `distmini`).

The body comparison now classifies each projection at every value whole
periods apart inside the face's parameter box (mitcad#4604). In the import
lab on dev (mitcad#4677) the second body's surface lies within 0.0033 mm
of the file's (1955 samples of the replay's body; the file's within
0.0024 mm of the replay's), its volume 2.3e-6 above the file's, and the
first body's within 0.0007 mm; 90 items parametric, none falling back.
The design's row now asks `surface deviation: 0.01` of both bodies, a key
of the design rows that checks the report's `max_deviation` of every
stored body. The second body ends with 133 faces against the file's 128,
all five more from Extrude25 (122 against 117 there): the pieces of the
ring's inner wall on one cylinder (mitcad#4611).

## The offset of faces carrying the faces joined smoothly to them (mitcad#4531)

**The rule.** The file's offset of faces (`OffsetFacesFeature`) also moves
the faces joined smoothly to the chosen ones, and keeps the roundings
between a moved face and a face that stays at their own radius; the file
has no flag for it. The import now writes `"carry_tangent": true` on each
`offset_face` it reads (`ops.rs`), and Offset Face with it
(`offset_faces_carrying_tangent`, `geometry/src/offset_carried.cpp`):

- the direction every chosen face runs along (a plane through it, a
  cylinder about an axis along it, a side extruded along it) is the
  chain's; where the chosen faces share none (planes all parallel, a
  sphere: the spherical pockets of mitcad#4443) they move alone, as before;
- the chain grows from the chosen faces through smooth edges into faces
  that run along it (a pocket's walls and corner roundings round it);
- the faces beyond its smooth edges that run across it are roundings
  between a moved face and one that stays (along the rim, at the foot):
  they are taken away, the chain is offset, and the edges where they were
  are rounded again at their radius, with their names;
- roundings named by a rounding feature (`F<k>:fillet(E{a|b})`) take
  their two sides from the name and are taken away feature by feature,
  the last first (features whose roundings meet smoothly together), and
  made again in the features' order, so a rounding of the edge between
  two earlier roundings comes after them. A piece of a rounding at a
  corner, which meets only one of its sides, comes again with its
  rounding's edges. Others are measured by the faces they meet, in layers.

Tests: `geometry.offset_face_carried_chain` (a rib between two pockets
rounded at the rims and feet, its walls and corner roundings offset by
-0.1: the result is the plate with both pockets grown by 0.1, the rim and
foot roundings at their radius, once with roundings made by the kernel
directly and once by Fillet), the model test
`offset_face_carrying_its_tangent_chain_reaches_the_kernel_and_stays_out_of_old_files`
and the import test of the offset's definition (`dressup_tests.rs`).

**The reported design `98a29231` (and `24523ade`), OffsetFaces1 (item
69).** In the import lab the rule finds the file's faces: along z, 10
chosen faces grow to the 34 walls, bevels and corner roundings round both
pockets, the faces the file moves; 74 roundings beside them, 66 read by
their names from 9 rounding features, 8 corner pieces. The rim roundings
of the two last features (F68 and F66, 10 and 11 faces) are taken away in
about a second. The item still falls back, with a cause of its own
(mitcad#4600):

- the rim rounding of Fillet21 round the first pocket (9 faces) runs from
  one of the rib's bevels round the pocket to the other and ends there;
  the geometry kernel's removal of faces refuses it ("unable to remove the
  feature"), also before the later rim roundings are taken away;
- taken away at once with every rounding before it, the removal runs past
  the item's minute (and so did one removal of all 74);
- on the file's stored state the definition was not tried, its time over
  first (and the stored bodies carry no feature names to read).

| Group (`98a29231`, 88 items; `24523ade` the same) | Before | Achieved / target | Cause of the gap |
|---|---|---|---|
| items parametric | 84 | 84 / 85 | OffsetFaces1: the rim rounding ending at the bevels is not taken away (mitcad#4600) |
| OffsetFaces1's chain (the faces the file moves) | 10 chosen, steps at the seams | 34 / 34 | |
| roundings beside the chain read (radius and sides) | none | 74 / 74 (66 by name, 8 corner pieces) | |
| roundings taken away | 0 | 21 / 74 | Fillet21's rim ring refused by the kernel's removal of faces |

## The slot's full round through round posts at once (mitcad#4548)

The design `0974db2f` of the section "A slot's full round through round
posts (mitcad#4489)": Fillet9 (item 23) rounds the
slot's eight floor edges with 0.5 in one operation. Port patch 4548 makes
that operation valid in OCCT, on the import's replay of the body before
the item and on a synthetic body (geometry.port.4548): the two walls'
roundings of each mouth meet on their common contact line along the
slot's middle (patch 4043's rim ride, each floor edge in two pieces) and
end at one point inside the plate where the foot rounding prolonged cuts
them. Four faults stood in the way, each in the ride's steps
(ApplyRides): the rider's piece ending on the hole's arc did not ride;
the plate, holding no fillet curve once the blends meet, was rebuilt
whole round the strip it loses, because the corner prolonged its edge
with the foot rounding only by a point past the edge's range (now a curve
of its own on both faces); the walls' edges stayed on the plate; and
where the hole's seam comes down to the slot's middle both contacts end
at that vertex, which no ride took. Patch 4548's section in
`third_party/vcpkg-ports/docs/opencascade-patch-tests.md` has the details.

In the import lab the design now comes in with every item parametric but
the occurrence (#26), its two bodies at the file's volumes. Fillet9 is
the file's state within 3.5e-7 (every face's area the same), with two
faces more: two of the four mouths' roundings stay two half faces each,
where the file has one. The final body has three faces more than the
file's (one more after Fillet10); `f3d.corpus_designs` therefore checks
the items and volumes, not the face counts. The design check warns that
the fillet hangs 0.02 mm past the edge of the face beside it (on four
faces): at each post's outside the full round ends on the foot rounding
prolonged, as in the file's own body.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric | 36 / 36 | |
| skipped | 1 (Component1, item 26) | an occurrence: places occurrences of a component, no geometry |
| modelling inputs read | 27 / 27 (0 inferred) | |
| sketches imported | 9 / 9 | |
| visibility | 9 hidden by the file, 0 otherwise | |
| final bodies' volumes | 2 / 2 within 1e-4 | |
| final bodies' face counts | 1 / 2 | Body1: 155 against 152, the full round's halves in two mouths (see above) |

## The lid's rim roundings measured face by face (mitcad#4607)

The lid `a6123cc1` (mitcad#4475, mitcad#4545) comes in with 46 of 46
items parametric and the replay matching the stored body, but before port
patch 4665 its final volume was 1.5e-5 larger than the stored one. The excess is 0.24 mm3 after
Fillet4 (#24, the top rim) and another 0.14 mm3 after Fillet5 (#25, the
bottom rim), also when they run on the file's own state before them
(mitcad#4545). Here both results were written with the dressup dump
(`MITCAD_IMPORT_DRESSUPS_ITEMS=24,25`) and compared with the file's states
face by face in OCCT's DRAW (OCCT lab), and measured with MitCad's own
measure (`mitcad-cli import` of the bodies written as BRep).

- **Not the measure.** MitCad measures the replay's body after #24 at
  26749.8446 mm3 and the file's state at 26749.6014 mm3, the import's
  numbers. Each face alone (in a solid of its own) measures as a
  high-order Gauss quadrature over the face's parameter rectangle does,
  within its 1e-5 precision. On the seven faces of the replay's rounding
  that have an edge off their boundary curve (below), OCCT's own
  `vprops` is 1.0e-3 to 2.5e-3 mm3 away from that exact integral per
  face, so its agreement with the file's volume on the whole body proves
  nothing. The replay's body and the file's state are the same point set:
  their boolean differences have no volume, and every new face of the
  file's lies on the replay's within 0.1 µm.
- **The rounding's pieces overlap.** The outline's four sides are arcs of
  radius 524.064 and its corners arcs of radius 8 that are not tangent to
  them: each corner circle pokes 5.4 µm out of its side's circle (centre
  distance 516.0697 against 524.0643 - 8), so side and corner cross at 2.1
  degrees. OCCT's fillet takes faces within 0.1 rad for tangent
  (`ChFi3d::IsTangentFaces`), rounds the rim as one chain, and ends each
  piece (a torus about the side's axis, a torus about the corner's) at the
  section through its edge's end. At each of the eight vertices the
  corner's piece starts inside the side's piece: a wedge 18.3 µm wide at
  the contact with the top face, narrowing to nothing at the wall, 0.0052
  mm2, lies in both faces. The edge between them has tolerance 0.019 (its
  vertices 0.027) and lies 18.27 µm off the other face's boundary curve;
  OCCT's repairs (`sameparameter`, `fixshape`) leave it so. The file's
  rounding ends its pieces at the two tori's intersection (tolerance 1e-4).
- **Face by face.** The wedges, integrated over the region between each
  off boundary curve and its edge projected on the face, about the body's
  reference point: after #24 eight wedges of 0.00521 mm2 and 0.0297 to
  0.0311 mm3 each, together 0.041692 mm2 and 0.2426 mm3, against the
  replay's excess of 0.041716 mm2 and 0.2432 mm3; after #25 sixteen wedges
  (the bottom rim's 0.0165 to 0.0179 mm3 each, nearer the reference
  point), 0.083384 mm2 and 0.3800 mm3, against 0.083432 mm2 and 0.3802
  mm3. The faces count each wedge twice, so the replay's excess is all
  in them.
- **Reproduced without the design.** The OCCT lab case
  `4607-rim-rounding-seams-crossing-at-two-degrees` builds such a plate
  (the same arcs crossing at the same points) and rounds its top rim with
  0.5: the same 0.0192 edge tolerance and 0.0183 mm off curve.

Ending the pieces at their intersection is OCCT port patch 4665
(mitcad#4665): the rim's pieces now meet where their surfaces cross, and
the design's row asks for the default volume tolerance again.

| Group | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric | 46 / 46 | |
| modelling inputs read | 45 / 46 (1 inferred) | Extrude8 (#18): its loop runs along curves the sketch no longer has (mitcad#4545, mitcad#4608) |
| replay matching the stored body | yes (169 faces) | |
| final body's volume | within the default 1e-5 with patch 4665 | before it, the rim roundings' overlapping pieces, counted twice (above) |

## The keyhole design's Fillet10: roundings of two features joined again (mitcad#4317)

The 0.89.0 release check found Fillet10 of the keyhole design (content
ids `64bd9e0e` and `ff3baa6d` under `MITCAD_F3D_BACKUP`) parametric only
after a retry on the file's exact state. Traced with the release's
mitcad-cli against 0.88.0's on the same file: every item up to Fillet9
comes out as before, each within its old tolerance of its history state,
but after Fillet9 the replay has 59 faces where 0.88.0 had 58. Fillet6
(the end face's edge round the head) and Fillet9 (the same edge along
the stem's top) leave two rounding faces on one torus, meeting at the
stem's wall. 0.88.0 joined them into one face (Fillet10's inputs name
the torus face `F16:fillet(…)` there). The release kept them apart: the
join rule of mitcad#4542 (two pieces of a rounding stay apart where the
end face and a wall, on different surfaces, meet at an end of their
edge) took them for pieces of one rounding. Fillet10 rounds up both of
the stem's walls from the chamfer to Fillet9's face. Its chains then end at
the vertex where the two torus faces and the wall meet, and OCCT cannot
end the rounding there ("the rounding's end does not meet the face at
the end"). All four definitions failed the same way, and on the file's
own state it builds within 2.0e-6. The rule now holds only for pieces
of one rounding feature (the same feature before `:fillet(` on both
faces), which is the hook's case (Fillet40's and Fillet41's own pieces).
Roundings of two features that continue one another on one surface are
joined as before (`geometry.join_rounding_contact_change`, its third
case).

## A suppressed thread whose faces no state holds (mitcad#4532)

In the same design (`98a29231`, and `24523ade`), Thread1 (item 37) is an
internal modelled M5x0.8 thread on three faces, suppressed in the file
through an item it depends on (state bytes `010000`). It came in as a
placeholder: "a threaded face was not found", also after the four
features of the runs suppressed before it (Extrude3, Extrude7, Fillet6,
Fillet7: items 5, 28, 29, 30) were built again, which took 112 s of the
import's 220 s.

- **Where the reference stops matching.** The thread's three faces are
  `bounded_face` inputs named `4[314]`, `3[314]` and `5[314]`, each between
  `1[301]` and `2[301]`. Operation 314 is Extrude3's (item 5, a cut of
  20 mm from Sketch3's three circles, suppressed itself, `000100`), and
  301 Extrude1's (the plate). Extrude3's side face names give tags 3, 4
  and 5 as the faces swept from Sketch3's c18, c16 and c17: the walls of
  the three holes the thread taps. The thread's operations (316 to 320)
  come right after Extrude3's (314, 315), so it was likely made on the
  holes right after them and moved down the timeline later. No state of the file holds the holes
  (Extrude3 has no result), so the decoder found the faces in none
  (`the face is not in the history state`) and gave them no point, axis
  or radius: only their names. The import looked for a threaded face by
  a point (`face_input`) or by the thread's ends (`.ipt` threads,
  `refs::resolve_cylinder_through`), both of which such a face lacks; so
  no rebuild could find it, the holes built or not.
- **Fix.** A face input without a point whose first name is one tag of
  one operation is found by that name (`Importer::face_by_side_name`,
  `core/import-replay/src/side_faces.rs`): the item of the operation, the
  profile curve its side face names give for the tag, and the replay's
  face that item's feature swept from that curve (the largest piece).
  With the closed runs built (mitcad#4177) Extrude3's feature has made the
  holes, and the thread is tried on their walls. Where the name leads to
  no face (no side face names, or the feature not built), the note says
  so in words: "no state stored in the file holds it, and no face built
  here is the one its name gives".
- **Rebuild time.** The features of the closed runs were unsuppressed one
  at a time, each a recompute of every feature after it (from item 5 on
  for Extrude3, then again from item 28 on, three times); a run's features
  were suppressed one at a time too. Both now go through
  `Document::set_suppressed_many`: one undo step and one recompute for
  them all.
- **The thread's start angle.** No state shows the thread's grooves, so
  its angle is not read; the import measures it where later states show
  a groove, and none does: the thread comes in without one (its inputs
  then not all read).

Narrow tests: `a_thread_suppressed_through_its_extrusion_finds_its_face_by_its_name`
(`core/import/src/tests/suppressed_tests.rs`, synthetic: a thread
suppressed through the extrusion whose side face it names, with and
without the extrusion's side face names),
`several_features_are_suppressed_in_one_step` (`core/model`), and the
design's `cli.f3d_plate_feet_rounding`, which now also asks for Thread1
suppressed with its definition. Not run on the design here (the branch
goes into a bundle); the import lab run that settles the rows below is
`import-lab.sh batch <worktree> import-f3d <list of both designs>`.

| Group (`98a29231`; `24523ade` the same) | Before | Expected / target | Gap |
|---|---|---|---|
| suppressed items with their definition | 5 of 6 | 6 / 6 | |
| Thread1's faces found | 0 of 3 | 3 / 3 | |
| Thread1's inputs read | | 0 / 1 | its start angle: no state shows its grooves |

## The thread's chamfer cone rounding falls back on whole thread faces (mitcad#4993)

`db73863f` item 143 (Fillet6, radius 0.5 round the five edges of the
thread's chamfer cone) was parametric and verified since port patch 0910
([f3d-rounds-3.md](f3d-rounds-3.md)). In the bundle checks from
bundle-dev-907 on it falls back. Its first definition gives the error
0910 had fixed on it: "fillet produced an invalid shape: the outline of a
face of the result crosses itself". The other definitions run out of the
item's time, and the retry on the file's exact state (state 97) fails
too (on the replay's own screw body, below). Its definitions, evaluated in parallel for the whole time, tripled
the processor time of `f3d.sweep_carried` (mitcad#4951).

**When it started: the import's whole thread faces (mitcad#4833), not
port patch 4431.** This is read from the check history
(`f3d.sweep_carried`'s processor time, one row per bundle check, no run of
its own) against what each check's tree holds. The checks were built on
different publish branches, so a time is not ordered by the check's
number:

| Checks | `ThreadSpec::whole_faces` | Port patch 4431 | Processor time |
|---|---|---|---|
| bundle-dev-888 to 894, 896 to 901, 903 to 906 | no | no | 428 to 574 s |
| bundle-dev-895, bundle-dev-902 | yes | no | 2121 s, 1899 s |
| bundle-dev-907, 911, 912 | yes | yes | 1576 to 1715 s |
| bundle-dev-908, 909, 910 | yes | no | 1422 to 2747 s |

All 25 checks from bundle-dev-888 to 912 follow the thread's whole faces
alone. Every check of mitcad#4833's thread join is high, with or without
patch 4431, and every check without it is low. bundle-dev-907 was the
first check on publish-dev-902, which brought fix-4833 in. The check
before it, bundle-dev-906, was built on publish-dev-903 and did not have
it.

Since mitcad#4833 the import's modelled threads come in with whole faces.
Each flank's, root's and crest's pieces (a face a turn) are joined into
one face over all the turns as the thread is built (`with_whole_faces`,
`geometry/src/thread.cpp`). The later items, Revolve4's chamfer cone (item
141) and the roundings at the thread's end (items 142 and 143) among
them, then run on those faces. Before that, the replay's thread was a face
a turn. The rounding along the thread joined the B-spline pieces next to
its own edges in its working copy (`surface_pieces_joined`,
`geometry/src/dressup.cpp`), so the face at the cap's end, the root
cylinder's piece, stayed one turn. That join leaves out a cylindrical band
closed round its seam ("it gave a face over more than the pieces"), and it
joins nothing where no B-spline face is in pieces. The thread's own join
joins every set of pieces on one surface, the root's and the crest's
cylinders too.

Item 143's rounding ends where its contact on the cone runs into the
root (an OnSame end, the root the face at the end), and patch 0910 starts
the cap there at the contact's crossing with the cone's circle on the
root. Now that root is one cylindrical face over several turns.

**The traced import on dev** (one run, `MITCAD_IMPORT_TRACE`,
`MITCAD_DRESSUP_TRACE`, `MITCAD_DRESSUP_TRIES`, `MITCAD_BOOLEAN_TRACE`):
- The thread (F7) joins its 35 pieces into 11 faces (`whole=35->11`).
  Revolve4's cut then runs on those faces, and its change differs from the
  file's by 2.3e-3.
- Each of the item's four definitions fails in the geometry kernel's
  first call (OCCT's fillet as given, 1.1 to 1.7 s). Each gives
  `BRepCheck_SelfIntersectingWire` on one face of the result. The middle
  of that face's bounding box is on the screw's axis, (0.0008, 0.025,
  30.432): a face that runs round the axis over the length of the thread
  (its faces reach from z 15.4 to 45.4). It is the thread's root cylinder
  in one face over all its turns, where the cap at the end of the rounding
  lies. The tries past the narrow faces find nothing to fill (2.6 to 32 s
  each), and that is where the item's time goes.
- The "retry on the file's exact state" (state 97) kept the replay's
  screw body (`kept Body1 (F2.b0)`) and replaced only the nut's. So it
  rounded the same replayed body and failed at the same place. The file's
  own screw body was not tried: the failure is not shown on the file's
  bodies.

So the first point where the replay differs from the file is the thread's
root, F7's whole root face. It is one cylindrical face whose outline runs
over several periods of its surface, with no seam. The file keeps the root
on a cylinder trimmed to one period (round 10 of mitcad#343, above in
f3d-rounds-3.md: "the stored cylinder is trimmed to one period starting
two turns below its basis's parameters"). Before mitcad#4833 the replay
kept it a face a turn, one period each. (The lab below found the cause in
the root's edge with the cone, not in the periods: the cap's points and
patch 0800's `ChFi3d_Recale` lie in the right period.) Joining the root in one period
with seam edges instead is not possible: each turn would be a loop of its
own, and a face with several outer loops is not valid
(`BRepCheck_Face::OrientationOfWires`).

**The item's inputs from the bundle check.** `f3d.sweep_carried`
(`tools/cli/f3d-sweep-carried-test.cmake`) checks #143 too: it must be
parametric and verified, with its inputs read and without a retry. Its
import runs with the rounding's own input written for DRAW
(`MITCAD_DRESSUP_DUMP` and `MITCAD_DRESSUP_DUMP_ONLY`, new here,
[development.md](../../../docs/development.md)) and the import's failure
dump (`MITCAD_IMPORT_DRESSUPS`), and keeps them and the import's standard
error in its work folder. bundle-dev-958 failed it as expected and left
eight inputs (four definitions in the replay, four in the retry), one and
the same body.

**The cause, in the OCCT lab** (port patch 4993 on the dev port chain, the
body as MitCad's fillet got it, OCCT's fillet of the five edges with 0.5):
- The result is invalid as in the import: a self-intersecting wire on the
  root (radius 20.967, z 15.48 to 45.43, u from -17.29 to 21.58).
- The root's outline: the cap at the rounding's far end starts 3.4e-6
  below the root's bottom edge (z 15.4819157, the circle where the root
  meets the cone) and crosses that edge 0.0021 rad (0.045 mm) from the
  corner. That is the crossing patch 0910 removed on the one-turn root.
- Patch 0910's correction there (`IntersUpdateOnSame`: the contact's
  crossing with the prolonged edge itself) was skipped. The corner lies
  1.09 rad past the end of that circle edge (its range 0 to 1.225), on the
  edge's prolongation. The edge's curve is stored as a trimmed curve of
  that range (`Geom_TrimmedCurve` round the circle; the root's other
  circle edge, at the near end, is a plain circle). The projection on the
  trimmed curve found no point past its end, so the corner kept the
  contact curve's point 3.4e-6 off the edge, and the cap from it crossed
  the edge.
- Port patch 4993: there the edge's curve and its curve on the face are
  taken as their basis curves (same parameters, unbounded as 0910 meant
  them). The corner moves onto the circle (the cap's end 4.5e-5 to it,
  `ChFi3d_CapFromPoint`), and the rounding is valid, 51 faces. The lab's
  shared set (377 cases) changes no other result, and OCCT's blend and
  chamfer groups fix, break and change nothing
  ([opencascade-patch-tests.md](../../../third_party/vcpkg-ports/docs/opencascade-patch-tests.md),
  section 4993).

Which step of the thread's join or of Revolve4's cut leaves that edge's
curve trimmed was not traced; a trimmed curve on an edge is valid, so the
fillet takes it now wherever it comes from.

The bundle check with the patch (bundle-dev-963, its `f3d.sweep_carried`
report) has #143 parametric and verified, its new faces and the file's on
each other within 0.01 mm, its edges found by their names in the file
(inputs read), in 1.28 s. That check failed the test only because the
replay stopped after #144 (mitcad#4951's `--last-item`, merged in the
meantime), and #143 is the report's last item (#144, Revolve3, comes
earlier in its order): the test took "no item with a feature after it" as
one past the last item replayed. The test now replays the whole timeline
again, as #143 is the last item, and checks #19, #137 and #143; an item
with no item with a feature after it is no longer taken as one past the
last item replayed (for `-DLAST_ITEM`).

| `db73863f` item 143 | Achieved / target | Gap |
|---|---|---|
| when it started | 1 / 1 | mitcad#4833's whole thread faces, from the check history |
| first deviation found | 1 / 1 | the root's edge with the cone a trimmed circle, crossed past its end by the rounding's contact |
| OCCT's fillet valid on the item's body (lab) | 1 / 1 | port patch 4993 |
| parametric, verified | 1 / 1 | bundle-dev-963's report |
| inputs read | 1 / 1 | the same |
| checked by `f3d.sweep_carried` | 1 / 1 | the whole timeline replayed, #143 being the last item |


## A pattern's copies of an inner circular pattern turned by its angle rounded (mitcad#5079)

`3282222f` item #51 (R-Pattern1) is a rectangular pattern of seven
columns, "Identical", 30.48 mm apart along the drum's axis. It copies a
counterbored hole (#48), its drill dent (#49) and the circular pattern of
the two (#50, C-Pattern3: 8 elements, "Identical", about the drum's axis).
C-Pattern3's angle is `-(d535)`. `d535` is an expression of two user
parameters, the segment's angle times (rows − 1) / rows, and its stored
value is exactly -26.25°. The stored bodies place the original row at
-13.125° + 3.75° × j (26.25° over the eight). Every copy of the row
(columns 1 to 6) lies at -13.125° + 3.7571° × j, which is 26.30° over the
eight: C-Pattern3's angle rounded to 0.1°, the precision angles are shown
with. MitCad's replay copies the row as C-Pattern3 made it, so element j
of every copy lies 0.058 × j mm off the file's counterbore wall. The face
check (mitcad#4830) refuses that, and #51 falls back (mitcad#5075).

**What MitCad does.** A pattern of features copies an inner pattern's
features at the places the inner pattern's own elements put them
(`originals` in `core/model/src/features/pattern.rs`: each copy is the
outer element after the inner element `ctx.feature_elements` stored). No
pattern definition copies an inner pattern's elements at other angles.
`inner_elements` only picks which of the inner pattern's elements are
copied (mitcad#2710). So no definition of #51 gives the file's walls.

**The rule on the corpora.** Two sources, read without a run of the
import:

- The vendor-API dumps of 366 designs of both corpora (all but 15 added
  later; the dumps' timeline records give each pattern's inputs and
  parameters, and each feature's output faces with their geometry). They
  hold 194 patterns and mirrors of features. Eight of them copy another
  pattern: a rectangular pattern of a rectangular one, three mirrors of a
  pattern, and four patterns of patterns in one design. In all eight the
  inner pattern's angle is a full turn (360°) or its distances are whole
  at the precision lengths are shown with (8.5, 134.8, 260, 3 and 10 mm).
  Rounding changes none of them, so none of them tests the rule.
- The parameter records of the 15 designs the dumps miss, read from
  their design segments (role, unit, name, value and expression of each
  model parameter). Their circular patterns' angles finer than 0.1° are
  C-Pattern3's (26.25°, this design) and one passage pattern of 19.2857°
  in `f43a378e`. `f43a378e` is a segment of the same drum. Its pattern of
  patterns (#17, a rectangular pattern of the dimples' circular pattern)
  has an inner angle of 22.5°, which rounding leaves as it is. #17 is
  parametric and verified, consistent with the rule but not a test of it.
  No rectangular pattern distance of these designs is finer than
  0.01 mm.

One finding limits the rule. Copies do not take a copied feature's own
parameters at the shown precision. In two designs (`b247` and `b252` of
the dumps) an "Identical" circular pattern of five copies of an
extrusion tapered -0.75° (shown -0.8°) keeps every copy's cone at a half
angle of 0.750000°, the original's. So if the rule holds, it applies to
an inner pattern's element placement only.

So the corpora neither confirm nor refute the rule: `3282222f` #51 is
its only case. A generated design would settle it. It needs a circular
pattern of a hole over 26.25° (rounds up), another over 26.24° (rounds
down), and a rectangular pattern of 1.005 mm steps. Each goes inside an
"Identical", an "Adjust" and an "Optimized" rectangular pattern, with
the copies' axes read from the dump's output faces.

**The reported designs (second round of mitcad#5079).** The designs
outside the two corpora that the import's reported-design tests read
(the folder beside `MITCAD_F3D_CORPUS`: 13 single designs and the 83
documents of one archive, `07f2d948`) have no API dumps. Their parameter
records and pattern records were read from their design segments, again
without a run of the import (the parameter decoder for each pattern's
angle and distances, the pattern's and mirror's input selections for
what they copy):

- Every circular pattern of features among them spans a full turn
  (360°), and every rectangular pattern distance but four is whole at
  0.01 mm.
- The four that are not: three rectangular patterns of the spring
  design `e4fd1345` (-9.3333, -8.6667 and -8.9143 mm, each an expression
  of the design's named sizes over a count), and one of a document of
  the archive (19.041 mm, typed with three decimals). None of them is
  copied again: the spring design's two later patterns copy one
  extrusion each and bodies of a component no pattern made, and the
  archive document's mirror copies an extrusion and a rounding of their
  own.
- The archive's patterns of patterns (its base document's path pattern
  and rectangular pattern) copy inner patterns of whole distances (10
  and 23 mm), which rounding leaves as they are.

So the reported designs do not test the rule either. Two points for the
generated design follow from the numbers:

- The stored inner angle of `3282222f` is -26.25° and the copies turn by
  -26.30°: the rounding goes away from zero at the half (a rounding half
  up would give -26.20°). A pattern of +26.25° beside the -26.25° one
  tells which of the two the authoring app does.
- A length rounded to 0.01 mm moves element j of a copy by at most
  0.005 × j mm, so the face check (0.01 mm) cannot see it below the third
  element. The inner rectangular pattern needs eight or more elements,
  and the copies' places are compared with the dump's output faces at
  1e-6 mm, not with the face check. 1.005 mm has no exact binary value
  (as millimetres it lies just below the half, as the file's centimetres
  just above it), so 1.006 and 1.004 mm beside it show the rounding
  without the tie.

**What repeating it would need (the owner's decision).** A pattern
option, not a substitute construction: each inner circular pattern
among a pattern's features would get an angle of its own for the copies.
That would be a parameter of the outer pattern, empty by default (the
inner pattern's own angle). The copies' inner elements would be laid out
again with that angle about the inner pattern's axis, carried by the
outer element. The import would set it to a parameter tied to the inner
angle by an expression that rounds it to 0.1° (MitCad's expressions have
`round`, `core/expr/src/lib.rs`), so that changing the inner angle still
drives the copies. #51 would then be parametric and verified against the
unchanged face check. Until the owner decides, #51 falls back and the
design's row stays out of the test (mitcad#5075).

| `3282222f` item #51 | Achieved / target | Gap |
|---|---|---|
| first deviation found | 1 / 1 | the copies' inner elements at 26.30° over eight, the original's at 26.25° (C-Pattern3's angle rounded to 0.1°) |
| rule confirmed on other designs | 0 / 1 | no other design in the corpora or among the reported designs copies an inner pattern whose angle or distance rounding would change; a generated design settles it |
| owner's decision recorded | 0 / 1 | open: repeat the rule by a pattern option, or leave #51 to fall back |
| parametric, verified | 0 / 1 | after the decision; no MitCad pattern copies an inner pattern's elements at another angle |
| inputs read | 0 / 1 | the item falls back |

## A strip's outline rounded past the rim it ends on, closed by the face beyond (mitcad#4421)

A knob nut (`240891d0`, a design under `MITCAD_F3D_BACKUP`, three copies;
item 8, Fillet2, radius 5, 18 edges). The nut: a hexagonal prism (across
flats 8) under a disc of radius 8.5 (z 4..6), its six sides bevelled up to
apothem 8 at the disc's underside (Chamfer1) and the bevels' corners
rounded with 6 (Fillet1). That leaves six thin lens-shaped strips of the
underside (at most 0.5 wide) between the bevels and the rim, each ending in
two points on the rim. Fillet2 rounds each strip's inner outline (a line on
a bevel between two short curves on the corner roundings) with 5.

- **What the ball does.** Its contact on the underside would lie 1.67 past
  the outline, past the rim, so the ball rolls on the rim (a convex edge of
  90 degrees) with its other contact on the bevel and the roundings, and
  the strip goes. Near each tip that contact reaches the rounding's edge
  with the disc's side, 0.48 short of the tip (a vertex of the rounding,
  the strip and the disc's side only).
- **The file's construction.** The rounding ends there: its last section
  (0.48 long, on the disc's cylinder within 6.6e-3 mm) is its edge with
  the disc's side, which grows over the strip's tip and the rounding's
  corner up to it. 2.403 mm³ added, 41 faces.
- **Before.** The geometry kernel had no end for it: no face lies across
  the end to cut the rounding by, and the corner at the tip (three sharp
  edges, one of them the strip's outline under the rounding) gave an
  invalid solid on the file's own state before the item (all six strips:
  42 faces, 2.19 mm³ taken away), and on the replay's (whose rim is split
  0.05 short of each tip). Its definitions ran out of the item's time
  and the item fell back.
- **Fix (port patch 4421).** Such an end is closed by the face beyond the
  rim: where the last section lies on that face within a five-hundredth
  of the radius, the rounding ends where it meets the face between the
  section's ends (the two surfaces' intersection), the contact lines end
  there, the rim and the outline's edge are cut at the tip (with the rim's
  further pieces up to the tip), and no corner is made. On the file's state
  before the item: 41 faces, 2.403144 mm³ added (the file 2.40322), valid
  after MitCad's widening of inherited edge tolerances (the body's corner
  roundings' edges lie 2.61e-4 off their faces, beyond their tolerance
  2.57e-4, as in the file's stored body); on the replay's state valid as
  built, its largest tolerance 1.2e-4. A first version ended the rounding
  along its last section itself (6.6e-3 off the disc's side): the item came
  in, but its edges carried that tolerance and the next item (Fillet3, 2.3
  along the rim's remaining edges) failed with the file's own edges and
  came in on edges inferred from the history.

In the import lab (the three copies): before, 14 of 15 parametric, Fillet2
fell back (its time over, 35 s into its third definition) and the stored
bodies replaced the replay; after, 15 of 15 parametric, 11 of 11 modelling
inputs read, each item within 4.3e-5 of its history state, the body the
file's within 0.0006 mm (volume +0.0042 %).

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `240891d0` 8 Fillet2 | 1 / 1 parametric, edges read, within 1.3e-5 of state 6 (41 faces both) | none |
| `240891d0` 9 Fillet3 | 1 / 1 parametric, edges read, within 4.3e-5 of state 7; 66 faces / 65 | the rim's rounding at 0 degrees in two faces: the replay's disc has its seam there (the file's elsewhere); the same on the file's own state before the item |
| `240891d0` whole design | 15 / 15 parametric; the body 77 faces / 76, volume within 4.3e-5 | the seam split above |

Tests: geometry.port.4421 (the nut made with OCCT alone, one strip and all
six) and the design's row `tools/cli/f3d-designs/240891d0.txt`
(f3d.corpus_designs).

## A wall's foot chamfered across ribs lower than the chamfer (mitcad#4672)

A holder (`3fe35ae9`, a design under `MITCAD_F3D_BACKUP`; 28 items, the
twenty-ninth link of the fillet-chamfer chain). A plate (z 0..2, 180 x 90)
with a wall along its back edge (y 88..90, 82 high), three ribs 15.5 wide
and 2 high standing against the wall (x 2, 81.75 and 161.5, from y 29 to
the wall) and gussets at the plate's ends (x 0..2 and 177..180). Chamfer1
(item 19, distance 3 both ways, tangent chain) takes the wall's foot on
the plate between the ribs: two edges of 64.25.

- **The file's result.** One planar face (z = y - 83, 610.94 mm²) from the
  gusset at x 2 to the one at x 177: along the two stretches the bevel
  from y 85 on the plate to z 5 on the wall, and over each rib, lower than
  the chamfer, a strip 1 wide above the rib's top, the rib's sides and top
  cut by the bevel; the gussets' inner faces each lose 0.5 mm². 601.5 mm³
  added (4.5 mm² of section along 128.5, 0.5 over three ribs of 15.5), 44
  faces from 43. (The figures from the stored states before and after the
  item.)
- **Before.** The replay's state before the item was the file's (within
  7e-15 by the history's measures). Each of the two edges chamfered alone
  in the geometry kernel gave exactly that result: its analytic piece's
  contact on the wall runs on along the whole wall, up to the gussets, and
  the chamfer goes on over the ribs and the other stretch. Both edges at
  once made two such blends over the whole wall, one over the other: an
  open, invalid solid (49 faces), "the chamfer would leave the body open".
  The other definitions failed too: the two edges as two chamfers one after
  the other lost the second edge (the first chamfer takes it away), and
  the ribs' edges inferred from the history gave another solid. The item
  fell back and the stored bodies replaced the replay.
- **Fix (port patch 4672).** A chamfer stripe whose pieces lie on an
  earlier chamfer stripe's run on past its edge (the same two faces, the
  same contact on one of them, its contact on the other on the earlier
  one's surface) is dropped, as stripes with coincident blends were
  (RemoveCoincidentStripes): its edge lies under the other's blend, as
  where it is not given. On the file's state before the item both edges
  at once now give the file's result (44 faces, 601.5 added, valid).

Fillet3 (item 21) fell back on dev as well (the coverage run of
8.12.2026); with port patch 4421 (mitcad#4421, now on dev) it comes in,
as on the branch of mitcad#4651 before this fix.

In the import lab (batch 2 of this branch, 12 s against 252 s in the
coverage run): 28 of 28 items parametric, none partial, fallen back or
skipped, no retry on the file's state; 19 of 19 modelling inputs read;
Chamfer1 by its edges' names in the file, within 6.2e-15 of its history
state; the replay's own bodies match the file's, face counts included
(volume within 1e-6, 0.0005 mm).

| Group (28 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 28 / 28 (before: 26, Chamfer1 and Fillet3 fallen back) | |
| feature inputs read | 19 / 19 (0 inferred) | |
| sketches imported, visibility as the file's | 9 / 9, 9 hidden / 9 | |
| final body | the file's: faces as the file's, volume -0.0001 %, 0.0005 mm | | (the plate, wall and ribs with OCCT alone, one
rib in the middle and three ribs with gussets, each stretch alone and both
at once) and the design's row `tools/cli/f3d-designs/3fe35ae9.txt`
(f3d.corpus_designs).

## A fin's chord end beside a fin on the circle: a groove the join filled (mitcad#4868)

The ring with fins at eight mouths (`49ccc315`, 45 items) fell back at
its extrusion #6 and the circular pattern #7 of it in every bundle check
from bundle-dev-917 on (and in -911), its final body then 1.85 mm off the
stored one; out of the test since (mitcad#5073). Each fin is two
extrusions of one sketch: #4 from a circle of radius 44.5 outwards, its end
on that circle, and #6 from the ring (radius 39.5) up to a line between the
circle's points at x = ±0.75, a chord 6.3 µm inside the circle at its
middle. The two parts touch only along the chord's ends, and the file keeps
the groove between them, 1.5 mm wide and 6.3 µm deep: its #6 has 7 new
faces, among them the chord's flat face (90 mm²) and the groove's end
(0.0063 mm²).

From the bundle checks' traces (14 and 15.12.2026): every definition of #6
added 450.024 mm³ against the file's 449.645 (+0.379 mm³, the groove:
two thirds of 1.5 mm by 6.3 µm, 60 mm long); its new faces lay on the
file's, but the file's chord face lay 0.625 mm from the result's faces (the
fin's side, the groove filled), so the faces refused it. The check history
places the change: bundle-dev-911, the only check of 911 to 916 with
mitcad#4392's branch, failed so; 912 to 916 without it came in; 917, the
first on a dev holding it, and every check since failed.

The cause is mitcad#4392's tangent contact (`tangent_gap` in
`geometry/src/boolean.cpp`): a plane and a cylinder whose axis runs
parallel to it, the gap between them 6.3 µm (within the 0.01 mm
tolerance), counted as a contact along a line, and the join made again
with a fuzzy value of that gap: the result had fewer faces and was taken.
But here the plane crosses the cylinder, and the lens between their
section lines lies in neither body (the chord part's material is on the
axis side of its plane, the outer part's outside the circle): a groove,
not a contact, and the fuzzy join filled it with material neither body
has. In mitcad#4392's case the lens lies in both (a rod 5.9 µm through a
cap's plane).

Fix: `tangent_gap` finds the middle of the lens where the two surfaces
cross (a plane and a cylinder, or two cylinders with parallel axes, outside
each other or one through the other) and asks each face's solid, by the
face's surface and outward normal, whether it holds that point; where
neither does, there is no contact along a line and the exact join stands.
Where both or one do, the gap stays as before.

Not run here (no builds for bundled tickets): the bundle check runs the
test and the design. The row returns to the test with `deviation trace:
yes`, so the check prints each modelling item's bodies against its
history state, the trace this ticket asked for to find where the final
body's 0.045 mm before mitcad#5073 (from #35 on, mitcad#4830) starts.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `49ccc315` #6 extrusion | expected 1 / 1 parametric (the exact join, the file's groove) | the fuzzy join on a groove, fixed here; to be confirmed by the bundle check |
| `49ccc315` #7 circular pattern | expected 1 / 1 parametric | fell back with #6 |
| `49ccc315` final body | 0.045 mm / 0.01 mm before mitcad#5073 | first departure not yet found; the deviation trace prints it |

Tests: geometry.chord_groove_join (the two fins on a plate, joined exactly
and within 0.01 mm: the chord's face stays, the volume the parts'), and the
design's row `tools/cli/f3d-designs/49ccc315.txt` (f3d.corpus_designs).

### The bundle check with the fix (bundle-dev-977)

#6 and #7 came in parametric, their bodies 0.0000 mm from their history
states. The trace names the first departure: every item up to the rounding
#30 (three edges at a fin's crest) lies 0.0000 mm from its state; #30's
replay is up to 0.31 mm off (at a fin's crest just under the top, radius
90), the state's samples 0.22 mm from the replay's there, the volume 0.06
mm³ more. The pattern #31 carries it to all eight fins. The rounding #34
then comes in parametric only after a retry on the file's exact state, still
0.14 mm off at another fin's crest, and the outer rim's rounding #35 falls
back after 81 s (#36 builds on the stored body, 0.0004 mm off).

That was not new with this branch: bundle-dev-943, -947, -952 and -953
show the same retry and fallback (with #6 still falling back there), and
-946, -948, -950 and -951 do not. 943 and 947 share fix-4927, fix-4923 and
fix-4917 (943 without fix-5016), and 946 held 943's other branches and
passed #34 and #35. fix-4923 changes a chamfer port patch only and fix-4917
only the final bodies' comparison, so the most likely cause is
fix-4927's walked-face conversions of the outermost fillet's faces
(`canonical_walked`, `geometry/src/canonical.cpp`). Its guards are a 1 %
change in a face's area and a change in the solid's volume of 1e-5 of
the whole, about 4 mm³ here. A boundary shifted 0.3 mm on a fin's narrow
face passes both. That conversion is not confirmed: it needs a
`MITCAD_DRESSUP_TRACE` replay of #30, and none was run here. The cause has
its own ticket, mitcad#5202, whose fix (a conversion that moves a face's
boundary farther than its fits explain is refused) is on dev; the design
is back in the test with it, its row naming #30, #31, #34, #35 and #36
parametric, and the bundle check shows whether #34 and #35 come in
without a retry.

bundle-dev-987 (with mitcad#5202): every item came in parametric, no
retry and no fallback, the final bodies within the row's 0.046 mm. Their
face counts, 283 and 230 against the file's 228 and 227, are those of the
checks of 14.12.2026 with #6 and #7 parametric: the row's 47 had been read
while they fell back. The extra faces are the circular pattern's split
cylinder (mitcad#4831) and the big cylinder's pieces (mitcad#5044), not
this ticket's join. The row is at 58. #30 still lies up to 0.31 mm off its
history state at a fin's crest, and the later roundings take it in. It is
a gap of its own, named in mitcad#5202.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `49ccc315` #6 extrusion | 1 / 1 parametric, 0.0000 mm | fixed here |
| `49ccc315` #7 circular pattern | 1 / 1 parametric, 0.0000 mm | fixed with #6 |
| `49ccc315` #30 rounding | parametric, 0.31 mm / 0.01 mm | the first departure, most likely the walked-face conversion (mitcad#5202) |
| `49ccc315` #34 rounding | parametric after a retry / without one | #30's departure upstream |
| `49ccc315` #35 rounding | 0 / 1 parametric | falls back on #34's 0.14 mm |

## A fillet of three arcs whose history step proves no edge (mitcad#5287)

The design `12ba73d9` (a pad, after mitcad#4125), Fillet2 (item 46):
one set of six edge inputs of radius `d83`, parametric and within 3.1e-8
of its history state, its inputs inferred. Read from the bundle check's
import trace of the design (no run of its own):

- **The inputs' names.** Three find their edges in the state before the
  item: each between a boss's end face `2[381]` and its inner side
  `4[381]` (both split in three by a cut and its pattern, operations 384,
  386 to 388), its ends on the cut's faces; the replay rounds them
  (`E{F40:end(r{c13})#k|F40:side(c15)#k}`, 22.125 mm each). The other
  three name the end face `2[381]` and a start face `1[375, 389]`, changed
  by operation 389, with the same faces at their ends as one of the inner
  arcs (`6[384]`, `4[384, 386, 387]`). Both faces are in the state
  before the item and meet in no edge there.
- **The history step.** The proof of mitcad#4375 would settle the
  inputs from the file alone: the item's step made three faces on a new
  surface (the three roundings), and the edges two supports of each share
  that the step deleted are the edges it replaced. Here each of the three
  has two supports or more, but they share no such edge (the trace:
  `NoTreatment(Census { new_faces: 3, one_support: 0,
  no_shared_deleted: 3 })`). So the step proves no edge, not even the
  three inner arcs that are rounded, and the import leaves out the three
  outer inputs (`without_stale_edges`) and takes the inner ones as
  inferred.
- **Not yet known.** Why the supports share no deleted edge: the inner
  arc kept by the step (its entity in the item's state), its faces meeting
  again in a new edge, or a face beside a rounding that maps to no face
  before (made again as a new entity on a surface several faces before
  share: the end face's and the inner side's three pieces may share one
  surface each). The import's trace now says it for every such face
  (`transition::untreated`, the trace lines `new face … replaced no
  edge`, `beside:` and `between supports:`); the design's next bundle
  check keeps them in its trace.

Once the step proves the three inner arcs, they agree with the names and
the set takes them as read (`proven by the item's history step`). That is
the file showing that its own resolution drops the three outer inputs:
its rounding replaced the three inner arcs alone. The row then drops
`inferred: #46`.

| Group (Fillet2, item 46) | Achieved / target | Cause of the gap |
|---|---|---|
| item parametric, verified | 1 / 1 (3.1e-8) | |
| edge inputs found by their names | 3 / 6 | the other three name two faces that meet in no edge in the state before the item |
| edges the history step proves | 0 / 3 | the roundings' supports share no deleted edge (cause traced by the new trace lines) |
| feature inputs read | 0 / 1 (inferred) | the step proves no edge |

## A fin's crest rounded 0.31 mm off its history state (mitcad#5202)

Design `49ccc315` (a ring with fins at eight mouths). From bundle-dev-943 on,
the rounding #34 came in parametric only after a retry on the file's exact
state and the outer rim's rounding #35 fell back. The deviation trace of
bundle-dev-977 named the rounding #30 (three edges at a fin's crest) as the
first item off its history state: up to 0.31 mm at the crest just below the
top, every item before it at 0.0000 mm.

The walked-face conversion of the outermost fillet (`canonical_walked`,
`geometry/src/canonical.cpp`) now refuses a conversion that moves a face's
boundary farther than its fits explain (`boundary_moved`): the area and
volume guards do not see a boundary moved along a narrow face. With it,
bundle-dev-987 and bundle-dev-997 had every item parametric. Neither #34 nor
#35 was retried on the file's exact state; the row names no item
`retried:`, so a retry would have failed the test.

#30 still lay up to 0.31 mm off its state in bundle-dev-987. The walk's
tolerances are 1e-6 to 1e-4 mm (`kWalked`). The guard allows a point to
move by twice what the fit, the pcurve's offset and the new curve explain
there, so a 0.31 mm move by a conversion would have been refused. The
departure is therefore most likely #30's own rounding, not its conversion.
That is read from the code; no `MITCAD_DRESSUP_TRACE` replay of #30 has
been run. To read it from the bundle check, a row with `deviation trace:
yes` now also prints the first item more than 0.01 mm off its state, either
way. It prints that item's own part of the trace with it: its walked faces'
conversions (`dressup-trace: walked …`, each with how far its boundary
moved) first among its geometry lines (`departure_trace` in
`tools/cli/f3d-designs.cmake`). Where no item is that far off, one line
says so.

| Item | Achieved / target | Cause of the gap |
|---|---|---|
| `49ccc315` #30 rounding | parametric, 0.31 mm / 0.01 mm (bundle-dev-987) | most likely the rounding's own build at the crest; the bundle check's departure lines tell |
| `49ccc315` #34 rounding | 1 / 1 parametric, no retry | none |
| `49ccc315` #35 rounding | 1 / 1 parametric, no retry | none |
| `49ccc315` in the test | 1 / 1 | none |

Tests: cli.f3d_design_rows (a stand-in import of three roundings: the
first one more than 0.01 mm off its state named with its own trace lines,
and one line when every item is within), and the design's row
`tools/cli/f3d-designs/49ccc315.txt` (f3d.corpus_designs).

### The cause in the trace, and the rule (second round)

The bundle check's trace of the design (the lines above) gave the cause.
Each of the three roundings has four faces beside it: the two cut faces
at its ends, a piece of the end face `2[381]` and a piece of the inner
side `4[381]`. The end face and the inner side are each three pieces on
one surface (the cut and its pattern split them). Beside each rounding,
one of the two pieces is a new entity of the item's state (the step made
it again): for the first rounding the end face's piece, for the other two
the inner side's. A face maps to the face before it by its entity, else
by the one face before it on its surface; with three faces before on its
surface it mapped to none. So the rounded arc's two faces were never both
supports: the supports' edges before were one the step kept and one whose
faces meet again in a new edge (`no_shared_deleted: 3`).

The rule (`transition::Step::map_faces`, used by the proof, by its
"met again" test and by `mapped_faces`): a face made again on a surface
several faces before share maps to the one of those pieces that no face
of the item's state is the same entity of. Where several are left (the
inner side: one piece kept, two made again), to the one of them that,
before the item, touched every face before that the faces beside it map
to by their entity or by a surface of one face (its own cut faces, which
the other piece never touched); where that does not single one out, to
none, as before. The pieces of the item's state on the same surface are
no witnesses. With it each rounding's supports are its two cut faces and
both pieces, the edge between the two pieces is deleted and not met again
(the rounding lies between them), and it runs round the torus' axis: the
step proves the three inner arcs, the arcs the names found agree, and the
set takes them as read. The three outer inputs, their faces meeting in no
edge, are no inputs of the file's rounding.

| Group (Fillet2, item 46) | Achieved / target | Cause of the gap |
|---|---|---|
| item parametric, verified | 1 / 1 (3.1e-8) | |
| edge inputs found by their names | 3 / 6 | the other three are references lost in the file (their faces meet in no edge before the item) |
| edges the history step proves | 3 / 3 | |
| feature inputs read | 1 / 1 (expected; the bundle check confirms it) | |

Tests: `transition::tests::a_face_made_again_on_a_surface_of_several_pieces_maps_to_its_piece`
(the piece no face keeps, the one that touched the faces beside it, and
no mapping where two pieces did), the trace test's ambiguous case, and the
design's row `tools/cli/f3d-designs/12ba73d9.txt` without `inferred: #46`.

## A reported backplate's mesh as arcs: a side in two faces (mitcad#5072)

With the mesh converted within 0.05 mm, the backplate's first converted
body had 101 faces against the file's 100. The faces compared one by one
with the file's stored body (by kind, area and box) leave one pair: a side
of 22 mm at x = 98.25 is two faces, one of 12 mm² and one of 10 mm², where
the file has one. Sketch1 draws that side as two vertical lines (`c287`,
`c291`), the second starting at a point of its own where the first ends
(the two points 1.4e-14 mm apart in the file's numbers), and no constraint
joins them. `c287` is held 10.75 mm from `c209` by a dimension, and the
sizes behind `c209` follow the projections of the converted rounds, whose
fits lie a few micrometres off the file's (radius 5.000002 to 5.000005
against 5.000000 to 5.000001). The solve moved `c287` by 5e-6 mm and left
`c291` where it was; both stayed within the tolerance and the regions
stayed the file's, so the sketch was kept, but the extrusion's two side
faces were 5e-6 mm apart and did not join.

The sketch import now also holds curve ends that the file keeps at one
place (within 1e-6 mm) and no coincidence joins (`sketch/touches.rs`,
`ends_together`): where a solve parts them, the sketch is solved again
with those ends held together, and the first solve is kept where that one
does not solve. Test: `ends_at_one_place_are_held_together` beside it;
`cli.f3d_reported_enclosure_meshes` checks the face count.

The enclosure's Extrude6 is not fixed by it. Before it, the replay has 38
faces against the file's 39: the converted plate's side and Extrude1's wall
below it lie on one plane and are one face in the replay (MitCad joins
faces on one plane, mitcad#1261), two in the file. Extrude6's result has the
file's 47 faces and volume to 0.007 mm³, but more area. Sketch3 solves
within 6e-7 mm of the file's.

The faces of Extrude6's own result (kept with `--accept-deviations`,
printed by `cli.f3d_reported_enclosure_meshes` in the bundle check) show
the cause. The extrusion's section runs from x = -109 to -5.5 and its
start face (346.65 mm², 1.9 % of its new faces' area, the part beyond
0.01 mm) lies on Extrude1's wall at y = -20.25, a face of 55372 mm²,
3.9e-7 mm off it, their outward normals opposite. The join merged the
tool's side at x = -109 with the body's side there (one face of
10120 mm²) but kept the start face and the whole wall inside the body,
where the file's wall loses the start face's area.

The join within the import's tolerance now takes such faces in
(`without_slit` and `slit_along_tool` in `geometry/src/boolean.cpp`): a
piece holding the tool that keeps two planar faces on each other, one
along the tool, their outward normals opposite and their planes no more
than 1e-5 mm apart, is joined again with the smallest fuzzy value up to
1e-4 mm that leaves no such faces, as many solids and every face; where
none does, the exact join stands. The other face is any planar face of
the piece near the tool (the wall's inner point lies far from the tool).
A first version took any two faces along the tool within the 0.01 mm
tolerance with opposite normals, and fuzzy values up to it: in the bundle
check it filled the groove of `geometry.chord_groove_join` (a chord's
flat face 6.3 µm inside a cylinder, mitcad#4868: 11 faces against the
exact 17, 0.38 mm³ more) and ran on every join of a design's path
pattern. Test: `geometry.start_face_on_wall_join` (the corner rebuilt,
the start face 3.9e-7 mm off the wall).

The same bundle check failed a hook design (`99ef321f`): its first
sketch's solve parted six pairs of curve ends the file keeps at one
place, and the solve with them held (the backplate's fix above) moved a
point by 4.0e-3 mm; Extrude2's profile then passed beside its target.
The sketch import now keeps the solve with the ends held only where it
moves the sketch no more than 1e-5 mm farther than the first solve
(`ENDS_MOVE` in `sketch/touches.rs`); else the first solve, as before
this ticket.

The next bundle check passed `geometry.chord_groove_join` and
`geometry.start_face_on_wall_join`, but Extrude6 kept the slit (the same
two faces, 3.9e-7 mm apart): the planes passed as parallel only within
1e-9 rad, and their distance was measured between their origins, which
lie far apart. The kept result's faces (`slit-after.json` of the test)
show the wall's normal 9.97e-10 rad off the start face's (its box falls
2.2e-7 mm over its 218 mm), at that limit within rounding: a wall from a
sketch solved within the file's noise. The planes now count as on each other where
their angle times the first face's size and the other plane's distance
from that face's middle are both within 1e-5 mm. The test now also joins
the tool turned by 2e-8 rad. On a failure, `cli.f3d_reported_enclosure_meshes`
also prints the joins' slit traces (`MITCAD_BOOLEAN_TRACE`): the test each
facing pair failed, or why a fuzzy join was not taken.

The check after that still failed, and its slit traces showed why. The
planes now passed (angle 9.97e-10, gap 3.4e-7 to 3.9e-7 mm). In three
joins of the import the slit was found and closed with a fuzzy value of
1e-5 mm; in the others the start face gave no point inside. The
extrusion's outline is a wall 0.9 mm wide, so its start face is a ring
(346.65 mm² in a box of 103.5 x 83 mm). The probe took the middle of the
face's parameters and a 4 x 4 grid over them, and all of those lie in the
ring's hole. The check now also tries a point 1e-3 mm inside each of the
face's edges (`slit_points`), and takes a pair where any of those points
lies along the tool and on the other face. Test:
`geometry.start_face_on_wall_join` now also joins a ring-shaped tool of
that width, turned 2e-8 rad.

| enclosure, Extrude6 | Achieved / target | Gap |
|---|---|---|
| first deviation found | 1 / 1 | the start face kept on the wall, 3.9e-7 mm apart, inside the joined body |
| parametric, verified | 0 / 1 | by the next bundle check |

| bundle check regressions | Achieved / target | Gap |
|---|---|---|
| `geometry.chord_groove_join` groove kept | expected 1 / 1 | plane against cylinder: not two planar faces |
| `99ef321f` Extrude2 parametric | expected 1 / 1 | the solve with ends held kept only within 1e-5 mm of the first's move; not run |
| `b832916a` PathPattern3 in time | expected 1 / 1 | the check now reads planes only and finds inner points only for pairs of planes within 1e-5 mm; not run |

## A groove's floor narrower than the ball, rolled on its rim (mitcad#4776)

A twisting handle (`437b1356`, a design under `MITCAD_F3D_BACKUP`; 25
items, the thirtieth link of the fillet-chamfer chain). A cylinder of
radius 8 (z 1..30) with an inserted knob; Extrude2 (item 10) cuts a crescent
groove down from the top to z = 5: the inside of a circle of radius 5.5
whose centre lies 12 from the axis, its floor a lens at most 1.5 wide
between the handle's side and the groove's wall. Fillet3 (item 11, radius
2) rounds the floor's edge with the wall; C-Pattern1 (item 12) repeats the
groove with its rounding six times round the axis.

- **The file's result.** The ball is wider than the floor: it rolls on the
  floor's outer edge (its rim on the handle's side) and takes the floor
  away; past the points where its contact on the wall reaches the groove's
  lips it rolls on until it touches the handle's side. One face from tip
  to tip (13.04 mm²), 3.46 mm³ added, 43 faces before and after.
- **Before.** The replay's state before the item was the file's. In the
  geometry kernel the walk past each lip, with the handle's side as its
  reference surface, took the ball's side on that surface from the floor's
  orientation. The groove is cut downwards, so the floor's plane faces down
  (reversed in the solid) while the handle's side faces out: the walk's
  inverse function sought the ball inside the handle, the point where the
  ball leaves the rim was not found, the end was walked again from the
  middle of the stripe and the result was an open shell. The dressup then
  built the rounding with the floor continued past its rim (the narrow
  face continued, mitcad#1819): 4.38 mm³ added, 20.7 % off the file's, and
  the item fell back; C-Pattern1, which repeats a fillet only where it came
  in parametric, fell back with it.
- **Fix (port patch 4776).** RolledCutToEnd's walk past the stripe's end,
  rolling on an edge with the face beyond it as its reference, gives its
  inverse function the ball's side on that face from the face's own
  orientation (only that side of Choix turned, the wall's side and the
  section's sense, which the walk itself reads, kept; a first form that
  took the face's orientation into Choix whole, also in four other rolled
  ends, turned the wall's side where the stripe's saved Choix was negative
  and broke other roundings), where that face bends away from the ball
  (the handle's side here; a flat face beyond, or one curving round the
  ball, keeps the side as before, so that a groove's end cap and a
  pocket's floor in a round wall are made as before). Fillet3 now comes in within 1e-5 of its
  history state, its rounding and a piece at each end (46 faces from 44);
  C-Pattern1 is verified with its copies of the rounding.

Fillet7 (item 24, the groove's outline on the handle's side rounded with
0.8, 42 edges) still falls back (its follow-up mitcad#4895). The file's
rounding of the floor is one face whose edges with the handle's side are
one along the rim (4.21 long) and one from each end of it up to a lip
(1.98); the kernel's is three faces, the rounding and a piece of its own
past each lip, so the rim is split at the lips, and the pieces' faces have
no names of their own (RolledCutToEnd does not record them as generated by
the rounded edge, as WalkedCutToEnd does since mitcad#1926). Their edges
are not among the replay's named edges, and 12 of Fillet7's 42 edge
references are not found; the rounding of the 30 found ran past the item's
time (its corners at the tops of two copies failed, "Failed to find
face"). One walk over the whole rim, from the stripe's middle to both ends,
was tried in the OCCT lab: it reaches both ends, but its approximation is
0.57 off (the contact on the wall up to 0.07 off the stripe's own),
against 2e-5 for the stripe, so it was not kept.

In the import lab (run 5 of this branch, 102 s against 274 s in the
coverage run): 20 of 25 items parametric (before: 18), none partial, 1
fallen back (Fillet7), 4 skipped: the component's insertion (item 2, no
geometry), Fillet2 (item 8, all 12 of its references lost, no change by it
in the file), Fillet4 (item 13, failed in the file) and C-Pattern2 (item 14,
its feature not imported, no change by it in the file). The stored bodies
replace the replay from Fillet7 on.

| Group (25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 20 / 21 (before: 18; 4 skipped with nothing to build) | Fillet7: 12 of its 42 edges not found (the floor's rounding three faces where the file's is one), the rest past its time |
| feature inputs read | 14 / 16 (2 inferred) | |
| sketches imported, visibility as the file's | 4 / 4, 4 hidden / 4 | |
| linked curves as projections | 17 / 18 | one curve of Sketch3 kept as fixed reference geometry (no single edge of the replay it follows) |
| final body | the file's (stored bodies from Fillet7 on), volume +0.0000 % | Fillet7 |

Tests: geometry.port.4776 (the handle and its groove with OCCT alone, the
groove's cylinder made upwards and downwards) and the design's row
`tools/cli/f3d-designs/437b1356.txt` (f3d.corpus_designs, its 20
parametric items, GeometricRelationship1's inputs inferred). The row is
out of the test while Fillet7 falls back (mitcad#4895): a design whose
item falls back tests nothing (mitcad#2739); bundle dev-1012 failed on it
as a checked row.

## A rolled end's cut pieces named: the groove's outline (mitcad#4895)

The same handle (`437b1356`), Fillet7 (item 24): the outline of each groove
on the handle's side rounded with 0.8, 42 edge references (per groove both
lips, the edges where Fillet33's rounding meets the side, the rim along the
floor's rounding and the edge from each end of the rim up to a lip).

- **The cause.** The geometry kernel's rounding of the floor (Fillet3) is
  the rounding up to the lips and a piece of its own past each lip, cut by
  RolledCutToEnd where the ball touches the handle's side. RolledCutToEnd
  did not list its piece as generated by the rounded edge (WalkedCutToEnd
  does since mitcad#1926), so Generated() gave the rounding's face alone,
  the pieces' faces got no names and their edges were not among the
  replay's named edges: the file's rim (4.21 long, the chain of the pieces'
  rims and the rounding's 3.34) and the two edges from its ends up to the
  lips (1.98, the pieces' edges with the handle's side) were "not in the
  replay", and the stored bodies replaced the replay from Fillet7 on.
- **Fix (port patch 4895).** RolledCutToEnd lists its piece with the faces
  the spine's edges generate, as WalkedCutToEnd does; no geometry changes.
  The rounding's three faces then carry the rounded edge's names, the rim
  is found as the chain of its three pieces along the file's arc (the
  import's search for the pieces of an open edge, `dressup_edge_match`) and
  the edges up to the lips by their middles and lengths.

Not settled here: the import lab was out of use before the replay with the
patch could be run (owner, 15.12.2026), so whether Fillet7 now builds is
for the bundle check of the design's row, which now lists item 24. The
earlier runs (mitcad#4776, runs 5 and 6) reported 12 of the 42 references
as lost in the file. Their inputs still carry their middles and lengths
(the 4.21 rim and the two 1.98 edges up to the lips of each groove), so
they are searched for by place, and the edges listed near them were the
rounding's rim (3.34) and the faces round the groove's top, none of the
pieces'. Those runs also had kernel failures at the tops of two copies of
the groove ("Failed to find face", where the handle's top face, its side
and Chamfer1's face meet) for the definition with the 30 edges found. With
the pieces named, the replay's state before the item has edges where the
file's references lie. The row carries `diagnosis:` until the bundle check
shows which of the two remains: the search or the kernel's corners. Its
output gives Fillet7's outcome, its note and its trace lines. The row is
built on port patch 4776 last in dev's chain (after 5253) and on 4895
after it. The whole chain of 575 patches applies on OCCT 8.0.1's source in
that order. 4776 is carried in its third form (RolledCutToEnd alone, the
inverse's side on the handle's side turned only where that face bends away
from the ball): its first form, which also changed four other rolled ends,
and its second, which turned the side at a groove's end cap and a strip's
rim too, broke other roundings in bundle checks; the two branches carry the
same patch file.

Tests: geometry.port.4776 (the handle and its groove with OCCT alone: the
edge generates the rounding and both pieces, upwards and downwards), the
refs test `edges_split_in_several_pieces` (an edge as the
chain of its pieces; not with one of them missing) and the design's row
`tools/cli/f3d-designs/437b1356.txt` (f3d.corpus_designs, 21 parametric
items, Fillet7 among them). With this patch the row is no longer out of the
test but a diagnosis (`diagnosis:`): the design is imported, its problems
shown as lines and not failures, until a bundle check shows Fillet7 built;
then the line goes and the row is checked in full.

## The fin copies' tops: the edge only the copies have, by volume (mitcad#5412)

`db73863f`'s C-Pattern1 (#138 in the row, item 140 in the trace) after
mitcad#5289: its definition with the fin's rounding (F143 and F144) is now
evaluated within the item's time from the replay's state before the item
(state 86), but neither definition is the file's. The fin alone adds
148.49 mm³ against the file's 152.10 (2.4 % off), the fin with its
rounding 147.89 (2.8 % off). The item is matched only from the file's
state 93, by the fin alone. Read from the trace and the dumped rounding
input of bundle-dev-1021's `cli.f3d_pattern_fin_rounding` (its
`steps.log`; no run of its own).

**Definition 1's end face 0.357 mm off is the missing foot rounding.** The
faces check measures the largest new faces first and stops at the first
face that is off. The four copies' sides (106.43 mm² each) lie on the
file's. Then the first end face measured, the copy at 162° (angles about
the nut's axis from the design's x axis; the original fin at 90°, the
copies 72° apart), is 0.357 mm from the file's surface. In the file every
copy's foot has the original's two rounding faces (3.92 and 4.84 mm²).
Definition 2 builds them at every copy (3.918 and 4.844 mm²), and its
sides (97.30 mm²) lie on the file's too.

**The copies differ at their tops.** The file's faces from the trace's
lists of state 93 and state 94 (the faces only in the file's state, with
their boxes), and the nut's cylinder at each fin from the vertices of the
replay's own body (the dumped input of the copies' rounding):

| Fin | The nut's cylinder (radius 25) at the fin's top (z 41.43) | The file's top | The replay's top (definition 2) |
|---|---|---|---|
| the original, 90° | ends below it: the cylinder's helical top edge runs from z 40.53 at 56.5° to 41.93 at 157.1°, and the fin's inner side is bare above it | 6.02 mm² rounding, three small faces, the bare inner side (2.20 mm²) | the same (Fillet5 verified) |
| the copy at 162° (its lens 156.2° to 167.8°) | the helical edge ends inside the lens, at 157.1° | 6.51 mm² and 0.35 mm² (z 41.64 to 42.68) | 6.02 mm² and 2 × 0.25 mm² |
| the copies at 234°, 306° and 18° | goes on above the fin's top, to the rim at z 42.36 | S-shaped: 4.17 mm² and 3.48 mm² (up to z 42.69, 1.26 above the fin's top), 2 × 0.36 mm² at the tips; the side's rounding starts at z 41.28 instead of 40.60 | 6.02 mm² and 2 × 0.25 mm² |

The copy at 18° is the one the file rounds last. In state 93 its unrounded
faces are there (its side of 106.43 mm², both 1.856 mm² planes), and
state 94 has three copies with the S-shaped faces (4.17 mm² three times,
the side of 101.03 mm² three times).

**The volumes account for the whole gap.** The file's states: 86 to 93
add 150.84 mm³ (the four fins and three copies' roundings), 93 to 94
add 1.255 mm³ and 6 faces (the rounding at 18°). Each fin adds
37.12 mm³ (Extrude7 and definition 1 alike). So the file's copies'
roundings add 3.61 mm³: 1.255 at 18° and 2.35 at 162°, 234° and 306°
together. That fits about -0.15 at 162° (the replay's rounding of each
copy, as the original's: -0.146 against the file's -0.160) and +1.25 at
each S-shaped copy. Three S-shaped copies at 1.40 mm³ each are 4.2 mm³,
the gap between the file's 152.10 and definition 2's 147.89 (4.21).

**The cause is mitcad#3375's.** Fillet5 names four edges, and the import
finds three. The trace's first name for its second input is the edge
between the fin's top (`1[515]`), the nut's cylinder (`4[348]`, `3[359]`)
and the fin's side (`3[515]`). On the original it finds "no edge between
the faces named", as the nut's top lies below the fin's top there, so it
is left out as an edge the file no longer has. At the copies at 234°,
306° and 18° the cylinder goes on above the fin's top and the edge is
there. The file rounds it with the others: the S-shaped blend
(mitcad#3375's second round measured it, the concave rounding first). At
162° the file left the edge as it is (mitcad#3375's tenth round; this
round took it to exist over part of the lens only). The distances the check
prints at its off points (0.04 and 0.08 mm, the replay's bodies before
the item and the file's alike) do not show this. They compare the bodies
before the item at one point, and the nut's top beside each copy differs
around the axis in both.

**What the definition with the rounding needs from state 86** is
mitcad#3375's open chain, unchanged:

1. the OCCT port patch for the S-shaped blend's ends at the fin's tips
   (its eighth round: the blend's prolongation cut by the nut's cylinder
   and by the concave rounding, and the cylinder's face extended over the
   strip the end takes away, up to 26 µm thick);
2. the dressup's order for a concave and a convex edge of one radius on a
   face narrower than their contacts (the concave edge first, then the
   convex edges it leaves along the fin's side);
3. a fillet set's edges rounded only where the body has them, and the
   import keeping Fillet5's fourth edge by its two faces. Both faces are
   named by the other three edges' names: the fin's top
   `F143:start(r{c4[c5,c5]#0,c5[c4,c4]#0})` and the nut's cylinder
   `F17:side(c7)`. The pattern's copies then find the edge by its name.

Neither 2 nor 3 builds a case before 1 exists (mitcad#3375's sixth
round), so this round wrote no code.

| Group (C-Pattern1, #138) | Achieved / target | Cause of the gap |
|---|---|---|
| definition 1's end face off, explained | 1 / 1 | the foot's rounding, missing in that definition |
| the copies' sides and feet against the file's | 4 / 4 | |
| the copies' tops against the file's | 0 / 4 | the file rounds the edge between the fin's top and the nut's cylinder, which only the copies have (at 234°, 306° and 18°; kept at 162°) |
| the volume gap accounted for | 4.21 / 4.21 mm³ | three S-shaped tops, 1.40 mm³ each |
| definition 2 matched from state 86 | 0 / 1 | mitcad#3375's open chain (1 to 3 above), first the OCCT corner at the tips |

## The groove outlines' ends at the handle's top (mitcad#5536)

The twisting handle (`437b1356`), Fillet7 (item 24) after port patch 4895
(bundle dev-1068): the item's 42 edge references are all found and
translated in 0.04 s, and the item still falls back. Definition 1 (all
edges, one rounding) failed in the geometry kernel after 51.61 s, at the
vertices where the handle's top face, its side and Chamfer1's strip meet
at the top of copies 1 and 2 ("Failed to find face"). Definitions 2 and 4
(the edges in sets) lost an edge of a later set to an earlier set's
rounding, and definitions 3, 5 and 6 gave way at their 20 s shares. The
stored bodies replace the replay from item 24 on. This round looked at
the kernel with OCCT alone in the OCCT lab: on an earlier replay's state
before the item (the same geometry; 97 faces against today's 96, its
dressup dump from mitcad#4776) and on the file's state 18 body (84 faces).
No MitCad build and no import run: the import lab is out of use.

Each groove's outline is one contour of 11 edges: both lips, the top's
two edges (along the groove wall's rounding and along Chamfer1's strip,
0.014 high at the side), the floor rounding's three rim pieces and the
two edges up to the lips. The side between two neighbouring grooves is
a land that narrows upwards, from about 2.2 at the lips' tops to 0.786 at
the top face. Near the top the rounding's contact on the side lies about
0.58 from its edge (the side and the chamfer strip are 72° apart there),
so the end of each groove's rounding reaches across the whole land into
the neighbouring groove's faces. The lab's trace cuts it by the
neighbour's wall rounding, its chamfer strip and the top face.

| Outlines rounded with 0.8 (OCCT alone, the replay's state) | Result |
|---|---|
| one groove (90°) | built, valid, 108 faces, -1.2945 mm³, 3.7 to 6.2 s |
| the groove at 150° alone (or at 210°) | fails at its top end beside the land at 180°: "Failed to find face" |
| two neighbouring grooves (30° and 90°) | fails: a faulty contour (status 0), 12 s |
| all six | fails at the two ends beside the land at 180°, 21 to 31 s, as in the import's trace |

- **The corner beside the seam (the import's failure).** The side is one
  cylindrical face. The replay's seam runs at 180°, through the middle of
  the land between copies 1 and 2 (the grooves at 150° and 210°), and
  splits that land's top edge into two pieces of 0.393. The end's walk
  stops where its contact on the side reaches the seam (at (-8, 0,
  29.565)). `PerformIntersectionAtEnd` then looks for the face beyond
  that arc (`ChFi3d_cherche_face1`), finds only the side itself (both
  faces of a seam are the one face), and throws "Failed to find face".
  The file's seam ends at a corner of the land at 0° and splits no land.
  This is the first point where the replay deviates for this item; the
  item's other inputs match.
- **Two ends crossing on each land (the next failure).** Without the
  seam, two neighbouring outlines still fail together: their ends reach
  past each other across the land, their contacts on the side cross once
  near the ends, and no corner joins two such ends. Port patch 0271 cuts
  stripes whose contacts cross twice; 4821 cuts three stripes crossing
  once past their ends. In the file's result the two roundings meet on
  the land's middle, cut by each other from where their contacts cross
  (z about 29.42) up to the top face: a face of 5 edges (0.2768 mm²) on
  each side of the middle, and the land's top edge gone.
- **On the file's own body.** It is no better input. There the floor's
  rounding is one face, each outline's chain splits at a turn at the
  rim's ends, and both pieces fail OCCT's approximation of the walked
  line ("adjustment by reprocessing the non-written points", status 4),
  0.1 s a groove. The replay's three-face floor rounding (port patches
  4776 and 4895) lets one groove build. The cause is therefore not
  upstream noise: both are kernel corners the chain does not make yet.
- **Why definition 1 takes 51.6 s.** Of one groove's 6.2 s, the stripe
  itself takes 0.2 s and the corners 0.4 s. `KeepFacesAcrossTangentEdges`
  (port patch 0870) takes the rest. The contact on the floor side runs
  from the floor rounding's middle face onto the piece past the lip and
  back, across tangent edges. The patch walks that run again on the
  middle face's surface as if unbounded, but it is a bounded B-spline
  whose domain ends at that edge. Both runs of a groove fail, after 2 to
  5 s each (21 to 31 s for the six grooves). The dressup then builds once
  more with the contours in the body's order: two builds, 51.6 s.

Follow-ups: mitcad#5540 (the two corners above, so that Fillet7 builds)
and mitcad#5541 (the re-walk that cannot succeed). The lab case
`5536-handle-outline-rounding` (with `5536-replay-before.bin`) holds the
table's first three rows. The row `tools/cli/f3d-designs/437b1356.txt`
keeps its `diagnosis:` line, which now names these causes.

| Group (25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 20 / 21 (4 skipped with nothing to build) | Fillet7: the kernel's corners at the top (mitcad#5540) |
| Fillet7's edge references found | 42 / 42 (before 4895: 30 / 42) | |
| Fillet7's corners built (OCCT alone, all six outlines) | 10 / 12 ends computed; 0 / 6 lands joined | the two ends beside the seam; the crossing ends on every land |
| final body | the file's (stored bodies from Fillet7 on) | Fillet7 |

## The outline rounding's time after port patch 5541 (mitcad#5650)

With port patch 5541 (bundle dev-1084) the twisting handle's Fillet7
(item 24) still fell back after 60.1 s: definition 1 gave way at its 20 s
share and went on on its worker, definition 2 was evaluated ahead in
2.2 s. In the OCCT lab, on dev's chain with 5541 (the lab case's shape
`5536-replay-before.bin`), one build of all six outlines now fails at its
corners in 1.6 to 2.0 s (66 edges, six stripes of eleven: the lab case's
rows take nine edges a groove, the two 0.021 long edges along Chamfer1's
strip at the top left out; the file's rounding takes eleven). Each stripe
walks in 0.1 to 0.2 s, 5541 leaves out the twelve runs it left out for
one groove, and the corners take 0.3 s. So the share went elsewhere.

- **A short edge beside the selection.** Where a rounding's piece past a
  groove's lip meets the handle's side, the replay's body holds a closed
  edge (one vertex at both ends) on that piece, 0.00000575 long (0.018 at
  groove 90), at a vertex of tolerance 0.00177 that the lip's outline
  edge shares. The dressup's `short_edge_beside` (mitcad#4855) took it for
  an edge shorter than 0.001 that is not one point: a closed edge never
  counted as one point. After the build as asked failed, `dress` built
  the rounding again at OCCT's tight tolerances (kTight, 3d approximation
  1e-6). In the lab that build of all six outlines took 119.2 s, against
  2 s at the defaults (one groove alone 7.6 s against 0.4 s). That is
  where definition 1's share went.
- **Where the tight build's time went.** 27 s in the six stripes' walks
  (3 to 5.5 s each against 0.15 s), 0.3 s in the corners, and 88 s in one
  stretch of `ChFi3d_Builder::Compute` between 0870's pass and the
  corners: the search for two open stripes whose contacts on a face are
  one line (mitcad#4650's rides). All six stripes lie on the handle's side,
  and the search asked `sameContact` of each of the 21 726 pairs of their
  contacts there, each with nine projections onto a whole contact line
  (long B-splines at 1e-6).

The fix, without a fallback and with the time limit as it was:

- Port patch 5650: the ride search leaves out a pair of contacts whose
  boxes lie farther apart than its tolerance; `sameContact` could not
  find them one line, so what the search finds is unchanged. 21 510 of
  the 21 726 pairs lie apart. The tight build of all six outlines takes
  19.7 to 21.5 s (119 s before), the build at the defaults 0.85 to 1.05 s
  (1.6 to 2.0 s), each with the same failure at the corners.
- `detail::one_point_edge` (geometry/src/one_point_edge.hpp): a closed
  edge no longer than twice its vertex's tolerance is one point, as two
  vertices overlapping within their tolerances already were (mitcad#4507).
  The handle's closed edges are 0.00000575 and 0.018 long, at vertices of
  tolerance 0.00177: the first is one point, and the second is not
  shorter than 0.001. So the dressup no longer finds a short edge beside
  this selection and makes no try at the tight tolerances.

**The lab's shape is not today's replay state.** It is an earlier
replay's state (97 faces against the replay's 96 in bundle dev-1084's
trace). Both have the floor rounding in three pieces a groove, and the
middle pieces agree (11.8739 mm² each). The end pieces do not: 0.5532 and
0.6234 mm² in the lab's shape (0.5532 and 0.5809 at groove 90), the
larger one holding the closed edge; 0.5832 and 0.5832 mm² in today's
replay (0.5756 and 0.5903 at one groove). Whether today's end pieces
still hold such an edge, and so whether today's definition 1 still makes
the tight try, was not seen. No import ran in this round (the import lab
is out of use). The bundle check's designs test shows whether
definition 1 now ends within a few seconds; where it does not, an import
with `MITCAD_DRESSUP_TRIES=starts` and `MITCAD_DRESSUP_DUMP_BUILDS`
names its tries and writes today's state for the lab. Fillet7 still fails
at the corners (mitcad#5540).

| Group (25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 20 / 21 (4 skipped with nothing to build) | Fillet7: the kernel's corners at the top (mitcad#5540) |
| Fillet7's definition 1: one build of all six outlines at the defaults (OCCT lab) | 0.85 to 1.05 s (1.6 to 2.0 s before) | the definition's other ways each make such builds; the bundle check gives its whole time |
| Fillet7's build at the tight tolerances (OCCT lab) | 19.7 to 21.5 s (119 s before) | the walks at 1e-6; no longer tried for this body |

## Where definition 1's time goes after port patch 5650 (mitcad#5650, second round)

Bundle dev-1163 (21.12.2026, the designs test's part 4, its trace kept in
the check's build) still shows the twisting handle's Fillet7 (item 24)
falling back: it was cut short after 60.0 s, and the design took 112 s in
all (slowest items: #24 60.10 s, #12 14.15 s, #16 4.75 s). The trace
of the item:

- **Definition 1 (all 42 edges).** The kernel's build as asked fails in
  2.64 s at the corners: "Failed to find face" at two vertices where the
  top face, the side and the top chamfer's strip meet, beside the land on
  the side's seam (the second cause of mitcad#5540). So one build is no
  longer the cost. The lab's build of the six outlines took 1.6 to 2.0 s,
  and 0.85 to 1.05 s with 5650. After the failure the definition wrote
  nothing for 57 s, until the item's time was over ("evaluated ahead in
  59.97 s", cancelled).
- **No try at the tight tolerances.** No definition wrote a failure at
  them, and the times leave no room for one. Definitions 3, 5 and 6 all
  started at 72.77 s, and the slowest failed as asked in 4.61 s at most.
  Its next search ended 25.39 s later, about 102.8 s, before the item
  ended at 109.27 s. `detail::one_point_edge` holds on today's state.
- **The ways past the narrow faces.** Definitions 3, 5 and 6 take parts
  of the same outlines on the same body and were evaluated side by side
  after definition 2 (2.51 s). Their builds as asked failed at the
  corners in 3.72, 3.92 and 4.61 s (the trace does not say which is
  which; "cannot join the roundings of two edges at a vertex", and at 5
  more vertices). Each then went on into the fillet's
  ways past the narrow faces (`past_narrow_faces` in
  `geometry/src/dressup.cpp`). That path is taken after any failure of
  the kernel's build at the exact size where a face beside the edges is
  narrower than the rounding reaches along it: here the land between two
  grooves, 0.786 wide at the top, where each rounding's contact lies 0.58
  from its edge. Its first search (`fill_overflow`, try 1, without walls)
  found nothing to fill ("no space past the far edges") after 25.39,
  9.34 and 14.45 s. Definition 1's 57 s fit the same path on all six
  outlines: a search writes its line only when it ends, and definition
  1's never ended.

These ways build the rounding on a changed body: faces continued, spaces
filled, walls taken away and put back, or rings. They do not round the
body as it is. They are substitute constructions, so by the rule on
fallbacks they are not optimised, and their time is not this ticket's
cut. The cut at the cause is the kernel's corners at the land's top
(mitcad#5540). Where the build as asked succeeds, definition 1 ends with
it, in the 2 to 3 s that build takes. mitcad#5540's first branch brought
Fillet7 in parametric (0.51 mm³ more removed than the file's, at the land
on the seam, still being fixed there).

**Today's state before the item.** The replay's state before Fillet7 has
96 faces against the file's 84, and state 18 matched its body within
0.0023 mm. Twelve more faces is two a groove: the floor rounding comes in
three pieces where the file has one face (mitcad#4895). The trace's
"faces only in the replay" are those pieces. At five grooves the middle
piece is 11.874 mm² and the end pieces 0.45 to 0.59 mm². At the sixth
the middle piece is 9.966 mm², beside pieces of 0.028 mm²; the trace does
not say where that groove's other area went. The lab case's shape
(`5536-replay-before.bin`, 97 faces) is an earlier state.

**What the next bundle check shows.** The row
`tools/cli/f3d-designs/437b1356.txt` has a probe (mitcad#5261) with
`MITCAD_DRESSUP_TRIES=starts`. Each of the dressup's tries writes a line
as it starts and another as it ends, a cancelled one too, with the ways
past the narrow faces marked (no narrow face or one found, rolled over,
rings, groove ends, over tangent far edges, over the narrow faces). That
gives definition 1's own split. The probe also has
`MITCAD_IMPORT_DRESSUPS=437b1356.dressups`, which writes the inputs of the
definitions the kernel failed or that were cut short. These are today's
state before the item, with its face names, for the OCCT lab
(`<build>/tools/cli/437b1356.dressups/`). The probe was taken out once
mitcad#5540 built Fillet7 (mitcad#6170, below).

| Group (25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 20 / 21 (4 skipped with nothing to build) | Fillet7: the kernel's corners at the top (mitcad#5540) |
| Fillet7's definition 1 within a few seconds | 0 / 1: the build as asked 2.64 s, then cut short at 60 s | the ways past the narrow faces after the kernel's corner failure (9 to 25 s a search for the smaller definitions); cut: mitcad#5540 |
| Fillet7's kernel builds as asked ending within 5 s | 4 / 4 (2.64, 3.72, 3.92, 4.61 s; each failed at the corners) | the corners: mitcad#5540 |
| tries at the tight tolerances | 0 (none wanted) | none |

## The corner of 5ef2dbd5's #39 at the tab's end (mitcad#5870)

5ef2dbd5's final plate (229 faces) lies 0.0216 mm from the stored body at
its worst point (the replay's samples 0.0155 mm), over the comparison's
`BOOLEANS_ABOVE` (0.01 mm), so its boolean differences run and the design
stays over its 15 s after the replay (mitcad#5280). Both worst points
lie at x = -6.2, y = 20.0, z = 162.7, in the corner of the rounding #39
(the trace's Fillet13, item 40): the rounding of the edges where #38's
rounding (radius 2 along the tab's start face, x = -6.5 to 6.5) meets
the side tori, as a tangent chain. Its edges are inferred from the
file's history of the rounding (`input_provenance: inferred`).

**The two final plates face by face** (the designs probe's dumped final
bodies, `cli.f3d_compare_booleans_probe`, in the OCCT lab; each face
sampled 5 x 5 against the other body, those near the corners 15 x 15,
and each against its own mirror image in the plane x = 0, the plate's
plane of symmetry):

| Where | the replay's faces off the file's | the file's faces off the replay's | the file's off its own mirror image |
|---|---|---|---|
| the whole plate, every face | 0.0026 mm | 0.0112 mm (#38's sliver), the rest 0.0063 mm | |
| #91's corners (x = ±0.4 to ±0.75, z 199 to 200.6) | 0.0009 mm | 0.0004 mm | |
| #39's corner at x = +6.2 | 0.0001 mm (corner face 0.3738 mm²) | 0.0001 mm (corner face 0.3737 mm²) | 0.0005 mm |
| #39's corner at x = -6.2 | 0.0007 mm | 0.0172 mm (the long rounding face), 0.0222 mm (#38's sliver) | 0.0131 mm, 0.0144 mm |

The replay's plate is its own mirror image at every face there (0.0000
mm). The stored plate is not: at x = +6.2 its #39 ends in a corner face
of 0.3737 mm², on which the replay's lies within 0.0001 mm; at x = -6.2
it has no corner face, and its long rounding face (a B-spline of
14.24 mm², the replay's 13.86 mm² and two corner faces) runs on to
x = -6.55 over the corner (the replay's ends at -6.22), down to
z = 161.46 (the replay's corner face 162.20). That is the 0.0216 mm. At
the same end the stored plate keeps #38's sliver of the start face
(0.0024 mm²) and its side torus is 0.246 mm² smaller than at the other
end (106.352 against 106.598 mm²).

**The bodies before #39** (the import's trace of the item): the file's
state has 94 faces, the replay's 93; only the file's has the sliver
plane at x = -6.5 to -6.22 and a side torus at x < 0 of 106.352 mm²
against the replay's 106.657. Where the replay's body has two edges to
round at each end (0.354 mm along the side torus and 6.688 mm along the
next torus, across the edge between the two tori, which are tangent:
1.7e-14 rad), the file's history names one edge of 7.041 mm from
(-6.224, 19.773, 162.275) to (-0.538, 22.507, 163.015). The import's
check at the worst point measures the bodies before as 0.0018 and
0.0022 mm away; that point lies on surfaces both bodies have, while the
edges that end there differ.

**Cause, as far as the final plates and the trace show it.** The first
deviation at that end is #38's: the file's rounding stops 0.16 mm short
of the edge's end at x = -6.5 and runs to its end at x = 6.5, on a body
whose two ends are mirror images (mitcad#5097: run on the file's own
state before #38, the kernel's rounding runs to both ends, as the
replay's). #39 then meets a different end at x = -6.5 in the file (the
sharp corner, a 0.157 mm piece of the old edge and the sliver), and the
file's #39 builds that end without a corner face. The replay builds both
ends as the file builds its x = +6.2 end, within 0.0001 mm. So the
plate's 0.0216 mm is the stored body's own construction at one of two
mirrored ends, on input that is the same at both.

**Not settled here.** Whether #39 run on the file's own state before it
gives the file's x = -6.2 end. If it does, the whole difference comes
from #38's short end, which the real rounding does not make on that
input; if it does not, the kernel's corner differs from the file's on
the same input as well. The designs row wrote #38's and #39's bodies in
a probe until mitcad#5907 was done (`probe: MITCAD_IMPORT_DUMP=5ef2dbd5.items
MITCAD_IMPORT_DUMP_ITEMS=Fillet12,Fillet13`), into the build's
`tools/cli/5ef2dbd5.items/`, and
`tools/import-dump/5ef2dbd5-tab-end-roundings.tcl` runs both items on the
file's own states before them in the OCCT lab: the faces at both ends
against the file's state after, and each against its own mirror image.

| Group (the final plate) | Achieved / target | Cause of the gap |
|---|---|---|
| the replay's faces within 0.01 mm of the stored plate | 229 / 229 (0.0026 mm at most, sampled) | |
| the stored plate's faces within 0.01 mm of the replay's | 227 / 229 | the -x end of #39 (0.0172 mm) and #38's sliver (0.0222 mm; a sliver gives the comparison no points, mitcad#5097): the stored body's own construction at one of two mirrored ends |
| #39's corners as the file's | 1 / 2 | the -x end: as above |
| #91's corners in the final plate within 0.01 mm | 4 / 4 (0.0009 mm) | (the item's own check measured up to 0.044 mm; later items replace those faces) |

## The groove outlines' ends crossing on the lands at the top (mitcad#5540)

The handle `437b1356` again, Fillet7 (item 24): the outline of each of the
six crescent grooves on the handle's side rounded with 0.8. With port patch
4895 every edge is found (mitcad#4895 above). The item still fell back
because the geometry kernel could not build the rounding. mitcad#5536 found
two causes with OCCT alone, on the replay's state before the item (the OCCT
lab's case `5536-handle-outline-rounding` and its shape).

- **The ends crossing.** Between two neighbouring grooves the side is a
  land that narrows upwards: about 2.2 wide at the lips' tops, 0.786 at the
  top face. Each rounding's contact on the side lies about 0.58 from its
  edge at the top, so the two contacts cross on the land below the top
  (the file's crossing at about z 29.42). Each end's corner was made as if
  the other rounding were not there (its cut over the neighbour's wall
  rounding, chamfer strip and top face). Then the two stripes' check
  against each other failed: a faulty contour, status 0, for any two
  neighbouring outlines.
- **The end on the seam.** The replay's side has its seam at 180°, in the
  middle of the land between the grooves at 150° and 210°. There the walk
  of the end's contact stops on the seam. The corner looked for the face
  beyond that arc, found the side itself and threw "Failed to find face".
- **Fix (port patch 5540).** After the corners, two stripes whose end
  pieces' contacts cross once on a face they share (or, where their walks
  were split at that face's seam, start at one point of it) and whose ends'
  cuts both end on one face beyond are cut by each other. Each end piece's
  contact on the land ends at the crossing X. The two blends' intersection
  R bounds both pieces from X up to Y, where it meets the top face (where
  the two ends' cuts on the top cross). Each end is then its cut on the top
  from Y to its other contact, and the rest of each corner's cut goes. That
  works for corners made over several faces and for a corner's single cut
  on the end face. An end whose contact stops on its face's seam keeps the
  piece walked on past it. The corner's walk along the face at the end
  skips the seam and takes the face on its two sides as one. The corner's
  check of the cuts made before it on the end face no longer takes the
  other end's cut for a fault where the two ends reach past each other so.

In the OCCT lab (`mitcadblend`, radius 0.8, the replay's state before the
item), against the chain without the patch:

| Outlines rounded | Before | With the patch |
|---|---|---|
| one groove (90°) | built, valid, 108 faces, -1.2945 mm³ | the same |
| the groove at 150° alone (its end on the seam) | "Failed to find face" | built, valid, 109 faces, -1.3055 mm³ |
| two neighbouring grooves (30° and 90°) | a faulty contour | built, valid, 119 faces, -2.5994 mm³ |
| the two beside the seam (150° and 210°) | fails | built, valid, 121 faces, -2.6248 mm³ |
| all six | fails | built, valid, 165 faces, -7.6706 mm³, the two ends meeting on every land |

Measured but not settled: the grooves alone take -1.2925 to -1.3088 mm³
each. Two neighbours take about 0.02 mm³ less than the sum of the two
alone, and the six together take -7.6706 against -7.8004 for their sum.
The volumes in a box round each land's top are the same in every
combination, so the difference lies elsewhere along the outlines. The
groove whose end stops on the seam takes about 0.011 mm³ more than the
others, its piece past the seam walked on a tangent plane.

Not settled here: the import lab is out of use, so whether Fillet7 now
comes in parametric is for the bundle check of the design's row. The row
`tools/cli/f3d-designs/437b1356.txt` then no longer carried `diagnosis:`
(it carries one again after the second round below), and Fillet7 (#24) is
among its parametric items.

Tests: geometry.port.5540, the OCCT lab's case
`5540-groove-outline-ends-crossing-on-a-land` and the design's row.
geometry.port.5540 is OCCT alone: a handle of radius 8 with two cone
grooves whose land narrows to about 0.65 at the top. Its two edges are
rounded with 0.8, the side's seam once away from the land and once on its
middle line, where the walks split. Both results are valid, one solid,
free of self-interferences, with one edge on the land's middle plane, and
remove the same volume (0.687258 mm³). With the seam on the land the
fillet failed before the patch ("fillets have too big radiuses").

| Group (Fillet7, item 24) | Achieved / target | Cause of the gap |
|---|---|---|
| the outline rounding built on the replay's state before the item (OCCT lab) | 1 / 1 | |
| lands where the two ends meet (OCCT lab) | 6 / 6 | |
| the lab case 5536-handle-outline-rounding's rows built valid | 3 / 3 | |
| Fillet7 parametric in the import | open / 1 | the bundle check of the design's row (the import lab is out of use) |

### Second round: the land on the seam and the band (mitcad#5540)

The bundle check of the first version (dev-1077) brought Fillet7 in
parametric. The row still failed: the final body's volume was 1.41e-4
below the file's (4084.2645 mm³ against 4084.8409), its surface 0.0267 mm
off the file's at the land on the replay's seam (180°), and it had 164
faces against 126. The item's geometric check found two new faces there
(0.1124 and 0.1052 mm²) up to 0.063 mm off, reaching z 30.063 above the
top face, where the file has two faces of 0.2768 mm² (5 edges) at each
land's top.

- **The land on the seam.** At each end the rounding's run on past the
  spine's end has its chamfer side's contact off its face already (from
  where that contact meets the top, z 30). It walks its side contact on
  across the land into the neighbour's wall rounding, where the corner
  cuts it. On the land at 180° that walk stops on the side's seam (z
  29.565). The walk goes on from the seam in a piece of its own, which
  holds no face on the chamfer side. The first version made the corner on
  that piece and left the piece before the seam uncut by the top face, its
  chamfer side reaching z 30.13. In the OCCT lab, on the replay's earlier
  state, the land had four faces of 0.105 to 0.122 mm², the result's top
  at z 30.1307. Port patch 5540's second version walks the two pieces
  again as one across the seam (WalkedRunOnAcrossSeamAtEnd), the side's
  surface unbounded. The end is then as at every other land: the two
  faces of 0.2768 mm² (5 edges each), the top at z 30.0000. The two ends
  cross on the seam itself (z 29.565, alike about the land's middle line).
- **The band.** geometry.suite.dressup's
  test_fillets_at_strips_within_the_tolerance failed. The roundings of
  two chamfers' edges ending at the two vertices of a band 0.0005 high
  were cut by each other as two ends reaching past each other. Ends whose
  vertices lie within ten times the larger of the spine and approximation
  tolerances (1e-3 at OCCT's defaults), or within a twentieth of the end
  pieces' width (about 0.28 here; the handle's land: 0.786 beside 0.9),
  are no longer such ends. OCCT's fillet fails there as before at any
  approximation tolerance (the bound by the tolerances alone let the
  dressup's tries at 1e-5 and 1e-6 build the band, bundle dev-1167), and
  the dressup merges the band.

The volume gap is not settled. The state before Fillet7 agreed with the
file's within 0.067 mm³ (4093.6369 against 4093.7037). The item's
geometric check put its main faces within 0.01 mm of the file's; its
volume figure ("the change 0.0000 mm³ off") takes off a slack of 7.3 and
3.2 mm³, so it says nothing at this size. The faces above the top
accounted for 0.0014 mm³ only (the lab's six outlines: 4084.7750 mm³ with
the first version, 4084.7736 with the second, both measured with the
adaptive integration). The default integration that the import uses
(BRepGProp::VolumeProperties without a precision, geometry's
mass_properties) put the lab's state before the item 0.559 mm³ low
(4091.8868 against 4092.4456, 1.37e-4), while on the rounded result it
was within 0.0012 mm³. The lab's state is an earlier replay state (1.2
mm³ off the import's before the item), so whether the gap is the
measure's or the geometry's needs the import's own bodies measured both
ways. The row therefore stays a diagnosis for this round, its output the
check of the second version.

| Group (Fillet7, item 24) | Achieved / target | Cause of the gap |
|---|---|---|
| the outline rounding built on the replay's state before the item (OCCT lab) | 1 / 1 | |
| lands whose two ends meet as the file's (two faces of 0.2768 mm², nothing above the top; OCCT lab) | 6 / 6 | (first version 5 / 6: the land on the seam) |
| the lab cases 5536-handle-outline-rounding and 5540-groove-outline-ends-crossing-on-a-land built valid | 8 / 8 rows | |
| Fillet7 parametric in the import | 1 / 1 with the first version (dev-1077) | |
| the final body within the row's tolerances | open | the volume gap of 1.41e-4 (first version), cause not settled; the face count (164 against 126) to be read from this round's output |

### The probe taken out (mitcad#6170)

The row's probe (mitcad#5650, above) imported the design a second time in
every bundle check: 41 to 56 s beside the 47 to 54 s of its own run, which
held its part of `f3d.corpus_designs` at 100 s. It asked where Fillet7's
definition 1 spends its time and for the inputs of the definitions the
kernel failed. Both are answered. In the bundle checks of 22.12.2026 the
kernel builds the rounding as asked at the first try (3.6 and 5.0 s in the
kernel, the whole fillet 6.0 and 7.8 s), the ways past the narrow faces
take no time, and no definition fails, so no inputs were written. Fillet7 is
parametric and verified in the own run and in the probe alike. The row has
the own run's measured `check time:` (52 s) instead.

What mitcad#5540 still asked was in the own run's report (its third round,
below). In those checks the final body's volume is 1.65e-5 below the
file's (4084.7736 against 4084.8409 mm³), its surface at most 0.0021 mm
off, and it has 162 faces against the file's 126.

### Third round: the row without its diagnosis (mitcad#5540)

Read from the design's own run in the bundle checks dev-1224 and dev-1227
(23.12.2026), alike in every figure below. Fillet7 is parametric and
verified, its inputs read.
The final body's volume is 1.65e-5 below the file's (4084.7736 mm³ against
4084.8409), and its surface lies at most 0.0021 mm from the file's, every
face of both measured. The gap of 1.41e-4 seen with the patch's first
version is gone. What closed it was not traced: the OCCT lab puts only
0.0014 mm³ of it on the second version. The row
`tools/cli/f3d-designs/437b1356.txt` no longer carries `diagnosis:`, so a
finding fails the design again.

One known difference is left, the face count (162 against 126), which the
row gives as `face difference: 36`. No material is missing: both causes are
faces in pieces.

| State | Faces, replay / file |
|---|---|
| before Fillet3 (#11) | 43 / 43 |
| after C-Pattern1 (#12) | 65 / 53 |
| before Fillet7 (#24) | 96 / 84 |
| the final body | 162 / 126 |

- **The floor's rounding, 12 faces.** Fillet3 is the first departure: three
  faces (0.449, 11.874 and 0.538 mm²) where the file has one, in each of the
  six grooves. The middle is made with rational sections (degree 2 across),
  the piece past each lip with quasi-angular ones (degree 6 across), and
  their ends meet only within 0.383 mm along the rounding, so the faces'
  join takes them for other surfaces.
- **Fillet7 along that rounding, 24 faces.** Its contact passes from one of
  the three faces to the next at four places in each groove. The join keeps
  a rounding's pieces apart where its contact changes face (mitcad#4542),
  so it has five faces there where the file has one.

Both go with the floor's rounding made as one face (mitcad#6284).

| Group (25 items) | Achieved / target | Cause of the gap |
|---|---|---|
| items parametric (no fallback, no partial) | 21 / 21 (4 skipped with nothing to build) | |
| Fillet7's edge references found | 42 / 42 | |
| lands whose two ends meet as the file's (OCCT lab) | 6 / 6 | |
| the lab cases 5536-handle-outline-rounding and 5540-groove-outline-ends-crossing-on-a-land built valid (second round) | 8 / 8 rows | |
| the final body within the row's volume (1e-4) and the import's 0.01 mm | 1 / 1 | |
| the final body's faces the file's | 162 / 126 | the floor's rounding in three faces, Fillet7's along it in five (mitcad#6284) |

## #38 and #39 of 5ef2dbd5 on the file's own states (mitcad#5907)

The run the section above left open:
`tools/import-dump/5ef2dbd5-tab-end-roundings.tcl` in the OCCT lab (the
branch's port chain, no patch changed) on the bodies the row's probe
dumped (`MITCAD_IMPORT_DUMP_ITEMS=Fillet12,Fillet13`). Each result is
compared with the file's state after the item face by face, both ways
(every face sampled 7 x 7 by the script, 9 x 9 in a second run; the numbers give both where they differ), and each end with its own mirror
image in the plane x = 0. Volumes to 1e-7 relative: `vprops` at its
default precision moved these bodies by up to 0.4 mm³ (the file's state
before #39 7687.58 against 7687.74), more than #39 adds at a small
radius, so the script now asks for that precision where it compares
volumes.

**#39 on the file's own state before it.** The file's state rounds one
edge of 7.041 mm at x < 0 and, at x > 0, the two the replay's body has
at both ends (0.354 and 6.688 mm). Run with those edges at radius 1 (the
radius whose result on the replay's body gives the replay's volume), the
kernel's rounding gives 95 faces and 7688.75 mm³, the file's 95 faces
and 7688.75 mm³. Every new face lies on the file's within 0.0008 mm (9 x 9: 0.0006),
every face of the file's on the result within 0.0003 mm (9 x 9: 0.0012 mm, the long
rounding face of 14.24 mm²). At x < 0 the result has no corner face, as
the file's; at x > 0 it has the corner face of 0.3738 mm², 0.0001 mm off.
On the replay's own body with its own edges the rounding gives the
replay's result exactly (0.0000 mm both ways). So the kernel's corner is
not the cause: given the file's input, #39 builds the file's -x end.
(The script's earlier pick of the file's edges by the nearest box centre
took a 2.2 mm edge across the chain at x < 0; the edges are now picked
by their lengths.)

**#38 on the file's own state before it.** The input is the same at both
ends: the file's state before #38 and the replay's agree within 0.0031 mm
both ways (the corner faces of the earlier rounding #37), and the faces
about #39's corner lie on their own mirror images within 0.0000 mm. The
edge is 13.000 mm from x = -6.5 to 6.5 in both bodies. The kernel's
rounding (radius 2, that edge) gives 93 faces and 7687.74 mm³, the file's
94 faces and 7687.74 mm³. Every face of the result lies on the file's
within 0.0000 mm, and every face of the file's lies on the result within
0.001 mm but one: the sliver of the start face (a plane of 0.0024 mm²,
x = -6.5 to -6.217), 0.0144 mm off (9 x 9: 0.0152). Both ends of the result are alike
(each its mirror image within 0.0000 mm), and both are the file's x = +6.5
end.

**Cause.** The plate's last 0.0216 mm starts at #38's x = -6.5 end and
only there. The file's #38 keeps a sliver 15 µm high of the start face
at that end, on input that is the same at both ends, with a definition
that names nothing that tells the ends apart (radius 2, one edge, both
ends at vertices of four edges, inputs read). The only thing that differs
between the ends is the direction of the edge: the sliver lies at the
end the edge starts from, and round 15 above found the same (at the
edge's start the wall grows up to the top and the start face keeps that
sliver, at its end the end rounding cuts the blend). That sliver ends
#39's tangent chain at that end in one 7.041 mm edge where the kernel's
#38 leaves two, and #39 then builds that end without a corner face, as
shown above. For #38 to come out as the file's, the rounding would have
to end differently at the start of its edge than at its end, by the
edge's direction rather than by the geometry: a property of the stored
body's construction, not of the definition as read. The real rounding
builds both ends alike, as the file builds its x = +6.5 end; building
the file's other end would be a construction the definition does not
carry, so nothing is changed here. Whether the comparison's booleans
should still run for this plate (they do because its largest distance,
0.0216 mm, is over 0.01 mm) is left to the owner.

| Group (5ef2dbd5's plate) | Achieved / target | Cause of the gap |
|---|---|---|
| #39 on the file's own state within 0.01 mm of the file's | 95 / 95 faces (0.0012 mm at most, both ways) | |
| #39's corners as the file's, on the file's own state | 2 / 2 | |
| #38 on the file's own state within 0.01 mm of the file's | 93 / 93 of the result's faces; 93 / 94 of the file's | the file's sliver at the edge's start (0.0144 to 0.0152 mm): the stored body's own end, by the edge's direction |
| the final plate within 0.01 mm everywhere | not reached (0.0216 mm) | #38's sliver, carried into #39's -x end (above) |

**The owner's decision** (22.12.2026): the plate's 0.0216 mm is accepted
as explained, for this plate only. The row gives it as
`accepted deviation: 0.025 mm on the stored body of 229 faces: <why>`
(f3d-final-bodies.md, "A row's accepted deviation"): the import measures
the plate by its points alone up to 0.025 mm, with no boolean differences
and no trace's cut, and takes it as matching. Every other body, and every
other design, keeps the import's 0.01 mm. No more lab work goes into the
file's -x end.

## A groove's floor rounding as one face (mitcad#6284)

The twisting handle `437b1356` came in with every item parametric and 162
faces where the file has 126 (mitcad#5540): the floor's rounding (Fillet3,
#11) in three faces in each of the six grooves, and Fillet7's (#24) along it
in five, where the file has one each.

- **Why three.** The rounding between the lips and the piece past each lip
  are one canal surface, made by the kernel as surfaces of two forms: the
  piece's last section, where the ball leaves the floor's rim, is 63 degrees
  wide and was measured as 297, so the piece got the sections meant for
  arcs over a third of a turn. The middle surface also ran on past the lips.
  Port patch 6284 gives the pieces the middle's sections, ends the middle
  surface at the lips and starts each piece with its last row.
- **Why the join would still have kept them.** At a lip the groove's wall
  and the handle's side meet, which the rule of mitcad#4542 takes for the
  rounding's contact passing onto another face. The rounding does not pass
  onto the side there: it runs beside it on both pieces, along the rim, and
  the side only comes round and cuts its end. The join now tells the two
  apart (`cut_by_the_face_beside` in `geometry/src/face_join.cpp`).
- **Fillet7 on the one face.** mitcad#5536 found that on the file's stored
  body the outline's contour splits at the rim's ends. Rim and cut go on
  from one another smoothly there and the two faces are tangent at the very
  point, so the rounding's width closes to nothing in it. On the replay's
  body the contour runs on through that point, on the one face as on the
  three: the join moves neither edges nor surfaces.

In the OCCT lab, on the replay's state before Fillet3 (44 faces): 46 faces
after it and 44 after the join; that groove's outline rounded with 0.8 gives
47 faces instead of 53, valid, one face along the floor.

Tests: geometry.port.6284, geometry.fillet_groove_floor_one_face (both
roundings through MitCad's own fillets) and the design's row, which now asks
for the file's 126 faces.
