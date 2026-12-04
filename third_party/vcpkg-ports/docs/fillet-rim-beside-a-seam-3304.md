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
  comes out invalid; not kept.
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

## Reports and tests

- `geometry.port.3304`
  (`geometry/tests/port/p3304-rim-rounded-beside-a-seam.cpp`): both
  spheres' rim and loop, and the torus' notch's edge and loop, beside the
  seam, one valid solid each, the volumes within 5e-4 of the notch turned
  0.3 rad away (the torus' notch's edge alone against its own volume).
- `cli.fillet_rim_beside_sphere_and_torus_seam`: the sphere's loop and the
  torus' notch's edge and loop with MitCad's commands, ok, with the
  volumes.
- OCCT lab case `3304-sphere-and-torus-rim-rounded-beside-the-seam`; the
  before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3304).
