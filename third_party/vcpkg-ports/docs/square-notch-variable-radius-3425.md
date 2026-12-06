<!-- SPDX-License-Identifier: MIT -->
# A square notch rounded with a variable radius past its walls (3425)

mitcad#3425, follow-up of mitcad#3305 ([square-notch-rounding-3305.md](square-notch-rounding-3305.md),
"The other groups", the first row). Back to the [port's README](../README.md).

## Overview

- **3425** keeps a variable radius at its end value where a rounding runs
  on past its spine's end at a corner and OCCT's law run on there falls
  towards no radius (elsewhere OCCT's law stays, as other applications'
  files built with OCCT have it), and lets the walk of a variable radius
  run past a face narrower than the radius. A square notch centred
  on a block's top edge, rounded with the top's outer loop with a radius
  from R at each edge's ends to 2 R at its middle, now rounds, each corner
  mitred; it failed at the notch's reflex corners once R was larger than
  about the notch's side walls.
- The stress corpus' cylinder items of the group are not solved: their
  first deviation is another one (below, "Not solved here").

## 3425-chfi3d-variable-radius-past-a-reflex-vertex-at-its-end-radius

### The case

A block of 4 by 3 by 2, a square notch of 0.36 by 0.36 and 1 deep centred
on the top's edge at +y (its side walls 0.18 long, its back edge 0.36), and
the top's outer loop (eight edges) rounded with a variable radius: MitCad
gives a set's law to each contour of the chain, and the chain turns at
every corner, so each edge is rounded from R at its ends to 2 R at its
middle (0.21 to 0.42). It failed at the notch's back corners, the reflex
vertices (PerformTwoCornerbyInter: "failed intersection of tangency lines
on common face"); with 0.21 to 0.3 it built. There the side wall's and the
back edge's roundings meet on the top about a radius past the vertex, at
(-0.18 - R, 1.32 - R): each rounding runs on past its edge's end by about
R.

### The first deviation: the law run on past the end

The corner of two blends prolongs each spine past its end
(ExtentTwoCorner, here by 0.63 on the side wall's spine of 0.18).
ChFiDS_FilSpine::Reset then completed the radii at the prolonged ends with
the end radii, and ComputeLaw interpolated one smooth law through R at the
edge's start, 2 R at its middle, R at its end and R at both extension
ends. Past the side wall's ends that law runs through zero (-0.08 at 0.21
past the vertex, where the other rounding's contact is met).

ComputeLaw now samples its law over the extensions. Where it falls below
half the smallest radius given (unless that is a hundredth of the largest
or less: a law given down to no radius, as some of OCCT's own tests have,
is left as it is), it
makes the law of the radii given on the
spine alone (those Reset added at the prolonged ends left out): mklaw's
constant pieces, as for radii given only inside the spine, carry the end
radius over the extension, C1 with the law inside (whose slope at its ends
is zero). Elsewhere the law stays OCCT's own, inside the spine as well:
it depends on how far the spine is prolonged, but other applications'
fillets built with OCCT have it, and MitCad's import compares with their
stored shapes. A box's three parallel edges rounded from 1 to 3, 3 to 1.5
and 2, each stripe ending on an end face, dip to 0.94 past their ends and
keep OCCT's law: the volume is the stored one (7882.294333). The law of
the given radii alone there took 1.2e-4 less, and the files fell back.
(An end replaced at the extension alone, OCCT's law kept inside, left the
law's slope of 3 at the notch's vertex against a constant past it: the
corners came out with tolerances of 0.06 to 0.14.)

### The second: the walk past the end stopped at the face's width

With the law right, the side wall's rounding was still walked only 0.18
past the reflex vertex: BlendFunc_EvolRad::GetBounds lets the solver's
point leave each face's parameter range by that range again, and the side
wall is 0.18 wide. The meeting point lies R past the vertex (0.21), so the
corner's edge on the top bridged the rest with its tolerance (0.02 to 0.03
for 0.2 to 0.21, then tolerances of 1e7 and more and an invalid solid).
GetBounds now enlarges each range by at least three times the radius at
the section as well (in the face's parameters, its resolution). The
constant radius' function is not changed: its blends of planes along
lines are analytic and not walked, and its walked blends were not part of
this case.

Each part alone is not enough: without the first, 0.21 to 0.42 and 0.25
to 0.5 still fail; without the second, every law with R over the side
walls' length gives an invalid solid.

### Results

In the OCCT lab (DRAW, mkevol and updatevol with (0, R), (0.5, 2 R),
(1, R) on each top edge; case 3425-variable-square-notch): the block takes
one valid solid with 18 faces and tolerances within 1e-4 for 0.21 to 0.21
(0.13235075, the constant rounding's mitred volume exactly), 0.21 to 0.3,
0.18 to 0.36, 0.21 to 0.42 (0.33537065) and 0.25 to 0.5; the block of 2400
by 1600 by 1000 with a notch of 190 rounded 110 to 220 (without the
stress item's holes), the block of 1000 by 200 by 1 with a notch of 0.48
rounded 0.28 to 0.56 when the notch is 0.6 deep, and the spline outline
of 2 by 3 with a notch of 0.29 rounded 0.17 to 0.34 (DRAW's interpolated
outline, each rim edge its own law) build valid too. Without the patch
the block builds only with 0.21 to 0.21 and 0.21 to 0.3, and every other
item of the case fails. 0.21 to 0.3 keeps OCCT's law (its run past the
side wall's ends dips to 0.13, above half of 0.21) and takes 0.20562684
both ways; the boxes of 40 and 50 take 7882.294334 and 9852.867917 both
ways, the volumes other applications store.

Only laws whose run past a prolonged end falls below half their smallest
radius change, and those failed before or ran their radius far below the
radii given past the end:
the lab's shared set is as before, and of OCCT's blend and chamfer groups
one case (complex/E2, a law of 15, 20 and 5) changes its area by 3e-5
(opencascade-patch-tests.md, section 3425). Where the law changes,
MitCad's own model of it (geometry's RadiusLaw, the interpolation of the
given radii, level at the ends) is OCCT's law there.

### Not solved here

(Taken up by mitcad#3500, [square-notch-variable-cylinders-hollowed-3500.md](square-notch-variable-cylinders-hollowed-3500.md):
the cylinders build with port patch 3500 (after 3383); the hollowed block
is built by MitCad's rounding over narrow faces, the back face taken away.)

- **The block of 1000 by 200 by 1 with its notch 0.5 deep** (the stress
  item's own form): the side walls' roundings reach 0.56 at the walls'
  middle, deeper than the walls (0.5): the ball touching the top and the
  wall there would have its contact on the wall below the notch's floor,
  inside the material. It fails with and without the patch; with the
  notch 0.6 deep it builds. A rounding of the given law does not exist
  there, so the refusal is right; the same holds for the spline outline
  of 1000 with the same notch and law.
- **The cylinder items** (a cylinder of 1 by 1000 with a notch of 0.12,
  its side walls 0.056 long along the rim, rounded 0.07 to 0.14; a
  cylinder of 3 by 4 with a notch of 0.36 rounded 0.21 to 0.42): on the
  thin cylinder the side wall's own walk fails before any corner, with or
  without the patch. Its first section is sought at 0.0019 of the edge
  from the spine's start (StartSol), 0.000107 from the face's edge at the
  reflex vertex, within the walk's tolerance of that edge (1e-4): every
  first step towards the vertex counts as leaving the face however short
  it is ("the walk drags"). Started three tolerances from the end (a lab
  trial, not in the patch) the walk goes on, and 0.05 to 0.07 builds; with
  the items' 0.07 to 0.14 the rounding of the rim meets the walls'
  roundings at the notch's front corners with tolerances of 0.2 (an
  invalid solid), and the walls' roundings at 2 R (0.14) are wider than
  the top between the wall and the rim (the contact leaves the top across
  the rim, w = 0.022 of 0.056). The cylinder of 3 by 4 builds with the
  patch but invalid (tolerance 0.7); without it, it fails. DRAW gives each
  of the rim's two edges (split at the seam) its own law where MitCad
  gives the rim's contour one law, so the lab does not reproduce MitCad's
  rim rounding there; what MitCad's own run gives decides.
- **Hollowed bodies** (a block of 4 by 3 by 2 or a cylinder hollowed, the
  notch cut through the wall into the void): the notch's back wall is the
  void's wall, as in 3305's hollowed row; not traced here.
