<!-- SPDX-License-Identifier: MIT -->
# A rim rounded beside a seam, a notch in the rim there (3304)

mitcad#3304, the stress corpus' sphere items of "fillet wider than the
face" and torus items of "would leave the body open" (follow-up of
mitcad#3165). Back to the [port's README](../README.md).

## Overview

- **3304** makes the roundings of a flat face's outer loop work where a
  notch in the rim lies beside the seam of the curved face the rim runs on
  (a sphere or a torus cut flat by a boolean):
  - a torus' rim that keeps both p-curves of the torus' other seam line is
    no longer taken for the face's seam (`ChFi3d_Couture`), so a rounding's
    end cut across the real seam limits it;
  - a stripe whose walk was split where its contact crossed a seam within
    reach of an end is walked again as one blend across the seam
    (`WalkedAcrossSeamAtEnd`), split far enough back into two pieces on that
    one surface, its contact on the seam's face split at the seam when it
    goes into the data structure (`ChFi3d_FilDS`);
  - the corner of two roundings (`PerformTwoCornerbyInter`) whose pivot was
    cut off the corner's vertex by the seam takes the pivot's end nearer to
    the vertex as the corner's, and its cut on the face at the end is split
    where it crosses that face's seam, the seam limited there.

## The cases

The stress corpus' sphere items: a sphere cut flat (25 at z = 15, 2 at
z = 1.2, 1200 at z = 720), a notch (a cylinder) centred on the flat face's
rim with its near side 1e-5 from the sphere's seam (clear of it or over it),
and the flat face's outer loop (the rim and the notch's edge on the flat
face) rounded. Its torus items: the upper half of a torus (1500 and 400, 30
and 8, 1.8 and 0.6) with such a notch on the outer rim, both rims and the
notch's edge rounded; and cylinders with a notch on the top rim beside the
seam line, the rim rounded with a variable radius.

Traced in the OCCT lab on the same bodies built in DRAW (`mitcadblend`),
before the patch:

| body | rim | notch's edge | rim and notch's edge |
|---|---|---|---|
| sphere of 25, notch 1e-5 from the seam | invalid | valid (3165) | invalid, 48071 taken |
| sphere of 25, notch 1 mm from the seam | valid | valid | invalid |
| sphere of 25, notch 3 mm from the seam | valid | valid | valid, 26.745 |
| torus of 30 and 8, notch 1e-5 from the seam | valid | invalid | invalid |

### The torus: the rim taken for the seam

`ChFi3d_Couture` takes the first edge of the face at the end that has two
p-curves on the face's surface for the face's seam. The half torus' rim is
its outer equator, the line of the torus' other seam: after the boolean it
keeps both p-curves of that line (from the half taken away), though the
face uses it once. The notch's end cut on the torus was tested against the
rim, the real seam (the meridian, from the notch at 0.63 up over the top)
was never limited, and the result's torus face had no seam: its wire open,
the shell unorientable (a volume of 18578.9 taken instead of 0.4813). A seam
is now an edge the face uses on both sides (`BRepTools::IsReallyClosed`).

### The sphere's rim: the stripe split at the seam

The rim is one edge from one notch vertex round to the other, its end at
the near vertex 0.0014 mm before the seam's line. Its walk stops where the
contact on the sphere crosses the seam and goes on with a second piece:
the stripe is split at the meridian section through the seam, past the
rim's end. The notch wall cuts the end: the cut runs from the flat face's
contact (0.163 past the seam) to the sphere's (0.120 past it), but between
them it dips 0.0014 mm back before the split section, into the first piece,
and the end's face got a self-intersecting wire. With the notch 1 mm away
the rim alone builds, but the corner of the rim's and the notch's roundings
runs 2 mm back along the rim, again across the split, and failed over to a
filling.

`ChFi3d_Builder::WalkedAcrossSeamAtEnd` (after the walk, before the
corners): where the end piece E of a stripe follows the piece P before it
at a section whose point on one side lies on a seam (an edge that face uses
on both sides) and on the other on no edge, the same two faces, and E is no
longer than twice the blend's width, P and E are walked again as one blend
X from P's other end to E's end, the seam's face unbounded (its surface's
period centred on the stretch P's contact runs over, as
`RolledEndToEndAcrossSeam` does). X is split back from the seam, four
widths (at most half of P) into P, into two pieces on X's surface: one with
P's other end, one with E's end; FilDS makes one face of pieces on one
surface (no section between them). The end piece carries the crossing
(`ChFiDS_SurfData::SetSeamCrossing`: the side, the parameter, P's and E's
points on the seam, and the move of each part's p-curve into the face's
period); `ChFi3d_FilDS` puts its contact on that face into the data
structure as two curves meeting at the point on the seam, each part's
p-curve in the face's period, the seam cut there as by the end of P and
the start of E (`ChFi3d_SplitContactAtSeam`). A contact the end's cut or
corner cuts short of the crossing lies on one side of it and is only moved
into that side's period.

### The corner of the two roundings

With the rim's end on one surface across the seam, the corner of the rim's
and the notch's roundings (`PerformTwoCornerbyInter`, the bevel) is found
2 mm back on the flat face, but its pivot, the notch's edge on the sphere,
is split by the sphere's seam and no longer holds the corner's vertex: the
side the pivot runs away from the vertex (`parcrois`) stayed false and the
two roundings swapped roles (the small one's contact on the sphere was cut
by the big one's surface where it does not reach). The pivot's end nearer
to the vertex is now the corner's. The big rounding's cut on the sphere
then crosses the sphere's seam: it is split there into two curves, each
p-curve in the face's period, and the seam limited at the crossing keeping
the part away from its nearer end, as `PerformOneCorner` does
(`ChFi3d_CutAcrossSeam`).

## Results

In the OCCT lab (case `3304-sphere-and-torus-rim-rounded-beside-the-seam`
and the traces of the corpus' bodies):

| body, notch 1e-5 from the seam | rim | notch's edge | loop |
|---|---|---|---|
| sphere of 25, rounded 2 | 19.2648 (away 19.2651) | 7.88693 | 26.7449 (away 26.7451) |
| sphere of 25, rounded 2.8 | 39.2772 | 16.7395 | 54.861 |
| sphere of 2, rounded 0.22 | 0.0193577 | 0.0081689 | 0.0269675 |
| torus of 30 and 8, rounded 0.8 | 38.2959 | 0.481338 | both rims 61.3182 (away 61.3135) |
| torus of 1500 and 400, rounded 40 | 4.78646e6 | 60617.3 | both rims 7.66478e6 |

Each is one valid solid; with the notch 1 mm and 3 mm from the seam the
sphere's loop takes 26.745 and 26.7448. The large torus takes 50^3 times
the small one's (0.481338 x 125000 = 60167 for a notch of 0.95 x 50 = 47.5;
the corpus' notch is 48).

## Not solved

- The small torus (1.8 and 0.6, a notch of 0.07 over the seam, rounded
  0.06; one of the twelve torus items): the rim's walk stops on the seam
  1.2e-5 past the rim's end and no piece is walked past it (the stripe has
  one piece, its end on the seam), and the notch wall's cut of that end
  fails ("Failed to get p-curve of edge"). Walking that end on across the
  seam (as above, with no second piece) builds the rim but its end's face
  comes out invalid; not kept. Traced further below.
- The cylinders (a notch on the top rim beside the seam line, the rim
  rounded with a variable radius, r at the seam to 2r opposite): the rim
  rounded with a constant radius beside the seam builds valid (a cylinder
  of 20 with a notch of 2.4 rounded 2.8 takes 197.661, as with the notch
  away; one of 1.5 with a notch of 0.18 rounded 0.21), but in DRAW the
  variable rounding (mkevol, updatevol, buildevol) fails on the first and
  is invalid on the second, and one of 0.5 with a notch of 0.06 rounded
  0.07 (wider than the notch) fails with a constant radius too. Not traced
  further.
- With the notch turned away from the seam, the torus' notch's edge
  rounded alone is an invalid solid (before this patch too; with both rims
  it is valid). Not traced here.

## The items left after the first merge

A second round (no change to the patch) built each remaining stress item
of this family in the OCCT lab on the chain with 3304, as the items
describe them (lab case `3304-seam-items-left-after-the-rim-fix`; the
items' own MitCad scripts were not run in this round). Of the lab's shared
set (116 cases) only that case and 3304's first differ from the chain
without 3304:

| items | body | on the chain with 3304 | with the notch away |
|---|---|---|---|
| sphere items of "fillet wider than the face" (fifteen; the constant ones) | spheres of 2, 25 and 1200 cut flat, notch 1e-5 or 2e-5 clear of the seam or 1e-5 over it, the loop rounded 0.16 to 96 | each one valid solid, the volume as away (26.7449 for the sphere of 25 rounded 2, 54.8611 rounded 2.8, 0.0269674 for the sphere of 2 rounded 0.22, 2.95681e6 for the sphere of 1200 rounded 96) | the same |
| sphere-cap chamfers (four, mitcad#3305's "corner 0.0013 past the seam") | sphere of 25 at z = 15, notch of 2.4 1e-5 clear, 4 across and 2 down; the sphere of 2 and of 1200 in proportion | each one valid solid: 412.257, 0.211021, 4.55903e7 (each failed on the chain without 3304) | 412.257 |
| large tori of "would leave the body open" | 1500 and 400, notch of 48 1e-5 over the seam, 2e-5 and 1e-4 clear, both rims and the notch's edge rounded 40 | each one valid solid, 7.6648e6 | |
| small torus over the seam | 1.8 and 0.6, notch of 0.07 1e-5 over, rounded 0.06 | invalid (an inside-out solid, -0.7828) | 0.0206997 |
| small torus clear of the seam ("cannot join roundings at a vertex") | the same, notch 1e-4 clear, rounded 0.084 | fails | 0.0434495 |
| tori with the notch wall's edge on the torus rounded (three of the twelve) | 30 and 8, notch of 0.95 1e-5 over or 2e-5 clear, both rims and the wall's edge on the torus from the notch's vertex beside the seam rounded 0.8 | invalid (-15389.7) | 61.1699 |
| thin tori ("cannot join roundings at a vertex") | 500 and 0.5, notch of 0.06 1e-5 or 2e-5 clear, rounded 0.05 | fails ("an edge met twice", the corner at the outer rim's vertex on the seam) | invalid too (3.98783 taken): not the seam alone |

Their first deviations:

- **The small torus over the seam.** The notch grazes the seam's line: at
  the seam the notch wall reaches the torus only up to z = 0.0568, and the
  rim's contact on the torus (z = 0.0667) crosses the seam 1.25e-5 past the
  rim's end and meets the notch wall 3.7e-5 past the seam. The walk past
  the seam drags (one point: the piece is shorter than the walk's guide
  tolerance) and the extension ends where it started, on the seam. The
  stripe's end on the torus then lies on the seam, not on an edge of the
  notch wall, so the end corner finds no face at the end holding it
  (`FindFace`) and goes to PerformMoreThreeCorner, which takes the seam's
  meridian for a third sharp edge at the notch's vertex and has no p-curve
  of it on the face it looks at ("Failed to get p-curve of edge", with the
  rim alone). Needed: the end on the seam taken as the end at the notch
  wall's edge past the seam (3.7e-5 away, under the walk's tolerance), the
  sliver of the torus between the seam and that edge under the blend
  consumed and the seam cut at the contact's crossing, the corner and the
  end cut then built as for a sphere (above).
- **The small torus clear of the seam.** The rim is a chain of two edges:
  the 1e-4 edge from the notch's vertex to the rim's vertex on the seam,
  and the rest. The walk stops where the contact on the torus crosses the
  seam, inside that short edge 8e-6 before the chain's end; the stripe's
  computation then raises "Geom_BSplineSurface: Weights values too small"
  (status Error). The same short piece past the seam as above.
- **The notch wall's edge on the torus.** The outer rim's stripe is split
  at the seam and walked again as one blend across it (WalkedAcrossSeamAtEnd
  above); the notch wall's rounding runs from the notch's vertex up to the
  seam at z = 3.40 and on past it in a second piece. Their corner at the
  notch's vertex is a bevel (PerformTwoCornerbyInter, the notch's edge on
  the flat face its pivot), the two contacts on the torus meeting 0.6 before
  the seam. The torus face comes out with a self-intersecting wire and the
  corner's blend face with a subshape of a bad orientation; with the notch
  away the same corner builds. Not traced to the crossing edges.
- **The variable-radius cylinders** (r to 2r): in DRAW the rim with the
  notch's edge is invalid beside the seam line (a cylinder of 20 with a
  notch of 2.4, 2.8 to 5.6: -13195.1; of 1.5, 0.21 to 0.42: -5.30978; of
  0.5, 0.07 to 0.14: -57.2336), with a constant r valid (208.192, 0.0878313,
  0.00325258). Not traced.

The sphere items with a variable radius (130 to 260 on the sphere of 1200,
0.22 to 0.44 on the sphere of 2) were not built in DRAW.

## Third round: what is left, traced (mitcad#3484)

No change to the patch. The stress corpus' failing list this family was
taken from was made on a build before patch 3304, so the items' own MitCad
scripts still have to be run again on a build with it. The rest was traced
in the OCCT lab on the chain with 3304 (lab case
`3484-variable-rim-beside-cylinder-seam`).

- **The small torus** (over the seam, and 1e-4 clear of it): the same fault
  as mitcad#3433's: a last stretch of the rim shorter than a walk step
  between the seam and the notch's wall. It is left to that ticket's patch.
  On the chain with 3304 the loop over the seam is still an inside-out solid
  (-0.782789), and the rim alone fails. With the notch 1e-4 clear, the rim
  alone and the loop both fail (a contour of two edges, the short one past
  the seam).
- **The thin tori** (500 and 0.5, notch of 0.06, rounded 0.05): the inner
  rim alone builds (1.99168 taken, with the notch beside the seam or away).
  The outer rim fails with the notch 1e-5 clear of the seam (with the
  notch's edge, with the inner rim, and in the loop). With the notch turned
  away, the outer rim and the notch's edge build an invalid solid (1.99615
  taken), the loop is invalid too (3.98783), and both rims without the
  notch's edge fail. So the outer rim is at fault with the notch away as
  well: its own fault, not the seam's. Not traced further.
- **The variable-radius cylinders** (r at the notch's vertices to 2r
  halfway round; the rim and the notch's edge): on the chain with 3304 a
  cylinder of 20 with a notch of 2.4, r = 2.8, takes -15025.8 beside the seam
  (away: 220.853). One of 1.5 with a notch of 0.18, r = 0.21, takes -6.33923
  (away 0.0937924), and one of 0.5 with a notch of 0.06, r = 0.07, takes
  -0.234786 (away 0.00365531). Each is an inside-out solid, the rim's blend
  face and the top with self-intersecting wires. With a constant r each
  builds valid, beside the seam and away (208.192, 0.0878313, 0.00325299). On
  the cylinder of 1.5, a radius changing by only 1 % (r to 1.01r) is also
  invalid beside the seam (-6.00881) and valid away (0.0878819). So the fault
  lies in the walked rim, not in the size of the change. The constant rim
  is analytic (one torus piece over the spine).

  The first deviation (the cylinder of 1.5): beside the seam the rim is one
  edge, from the notch's far vertex round to its near one, 9.0646 long on
  a circle of 9.4248. It is walked as one piece, -0.9097 to 9.8824 along
  the guide, past both of the spine's ends. That holds before any end cut
  (`WalkedCutToEnd` and the steps after it). The contact on the side runs
  from 0 to 9.0646, between the notch's two walls, as it should. The
  contact on the top has its ends' parameters at 6.6754 and 2.3891, its
  first after its last. Those are its true ends, -2.75 and 11.81, each moved
  a whole turn of the rim (9.4248) into the turn from 0. The ends' points on
  the top's rim edge lie a quarter turn round from the notch, and
  `CompParam` then trims the contact between them.

  The guide is extended past each end by 0.3 of the spine's length (2.72,
  `ChFi3d_FilBuilder::ExtentTwoCorner`), along the rim's own circle. The
  guide then runs from -2.72 to 11.78, more than one turn, so it overlaps
  itself near the notch. A point on the guide and the point a turn on are
  then the same point. With the notch away the rim is two edges split at
  the seam's vertex: two guides and three pieces, a piece over the notch's
  gap from -1.284 to 0, the rim to the seam (0 to 8.565) and the rest
  (8.565 to 10.015), each contact running forward, and the solid valid.

  Needed: the ends of a walked piece's contacts on a guide that overlaps
  itself kept in the walk's own range of the guide, not one turn of the
  rim off. Not yet found: which step computes those ends' parameters (the
  walk's crossing of the top's rim edge, or the point's projection on the
  guide afterwards).
- Not checked in the lab this round: the tori whose notch wall's edge on the
  torus is rounded, and the torus items of "cannot join roundings at a
  vertex" with a sphere, neck or sweep at the seam. Those items were all
  refused on the build before 3304, and their runs on a build with it are
  still to be made.

## Fourth round: the items run with MitCad (mitcad#3484)

The named stress scripts were run with mitcad-cli on dev 40103d819d; the
notch wall's edge on the torus is solved by port patch 3484, and the
variable-radius items build with MitCad. The results, and the thin and
small tori left, are in
[fillet-rim-and-notch-wall-beside-a-torus-seam-3484.md](fillet-rim-and-notch-wall-beside-a-torus-seam-3484.md).

## Reports and tests

- `geometry.port.3304`
  (`geometry/tests/port/p3304-rim-rounded-beside-a-seam.cpp`): both
  spheres' rim and loop, and the torus' notch's edge and loop, beside the
  seam, one valid solid each, the volumes within 5e-4 of the notch turned
  0.3 rad away (the torus' notch's edge alone against its own volume).
- `cli.fillet_rim_beside_sphere_and_torus_seam`: the sphere's loop and the
  torus' notch's edge and loop with MitCad's commands, ok, with the
  volumes.
- `cli.chamfer_rim_beside_sphere_seam`: the sphere of 50's loop
  chamfered 4 across and 2 down with the notch 1e-5 clear of the seam,
  with MitCad's commands, ok, taking the lab's 412.257.
- OCCT lab case `3304-sphere-and-torus-rim-rounded-beside-the-seam`; the
  before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3304).
- OCCT lab case `3304-seam-items-left-after-the-rim-fix`: the items of the
  table above, as they build on the chain with 3304.
- OCCT lab case `3484-variable-rim-beside-cylinder-seam`: the variable-radius
  cylinders of the third round, beside the seam and away, as they build on
  the chain with 3304.
