<!-- SPDX-License-Identifier: MIT -->
# A rim piece shorter than a step between a seam and a notch (3433)

mitcad#3433, the stress corpus' roundings of a top's outer loop where a
round notch in the rim lies 1e-4 to 1e-5 mm from the side face's seam
(follow-up of mitcad#3172 and mitcad#3428). Back to the
[port's README](../README.md).

## Overview

- **3433** makes the rounding of a cone frustum's top loop work where the
  notch's near side lies 1e-4 to 1e-5 from the cone's seam line: the rim's
  analytic rounding (a torus) is carried on across the seam over the short
  piece past it to the stripe's end and split back into two pieces on that
  one surface (`ChFi3d_Builder::AnalyticAcrossSeamAtEnd`, beside port patch
  3304's `WalkedAcrossSeamAtEnd`), so that the end's corner with the notch's
  own rounding lies on one surface.
- **mitcad#3573** takes chamfers alike (the cone's rim and the notch's
  edge chamfered beside the seam, and the stress corpus' cones with the
  notch over the seam's end), and makes the join of a stripe's two ends
  over a notch (`JoinOverNarrowFaces`, mitcad#2970) keep the notch's own
  blend where it reaches past the joined one: with the notch 0.01 to 0.5
  from the seam the chamfer had come out a valid solid without the notch's
  bevel. It also traces the cone items hollowed first (S4353, S7588).
- Not solved here, traced: the same topology on the spline plate and the
  small spline outlines (a closed, non-periodic side surface, the rim's
  rounding walked, not analytic) and the variable-radius cone item; not
  traced: the notch about 0.4 of the blend's width from the seam
  (below).

## The cases

A cone frustum (DRAW's `pcone`, MitCad's Cone: the seam line at +x) with a
notch (a cylinder) centred on the top's rim, its near side 1e-4 (or 1e-5,
2e-5) along the rim from the seam, and the top's outer loop (the rim and the
notch's edge on the top) rounded:

| body | notch | rounding | before | after | notch turned 0.3 rad away |
|---|---|---|---|---|---|
| 3 to 0.5 over 1000 (S1693) | 0.12 across, 0.5 deep, 1e-4 clear | 0.07 | invalid solid, 0.0030445 taken | valid, 0.003236 | 0.003236 |
| the same (S4353) | 1e-5 clear | 0.07 | valid, 0.003236 | valid, 0.003236 | 0.003236 |
| 2 to 1 over 3 (S2095, S9529) | 0.24 across, 1 deep, 1e-4 clear | 0.1 | invalid solid, 0.0053221 | valid, 0.0065991 | 0.0065991 |
| the same (S7588) | the same | 0.14 | invalid solid, 0.0109376 | valid, 0.0129386 | 0.0129386 |
| 1000 to 400 over 2000 (S4060) | 96 across, 400 deep, 2e-5 clear | 56 | invalid solid | valid, 886100.1 | 886100.1 |
| 3 to 0.5 over 1000 | 0.12 across, 1e-4 clear | 0.05 | invalid solid, 0.001541 | valid, 0.0016673 | 0.0016673 |

The volumes are taken in a box about the top (OCCT lab case
`3433-rim-sliver-between-seam-and-notch`, `mitcadblend`); MitCad refused
each invalid one as "the fillet is wider than the face beside its edge".

## 3433: the analytic rounding carried across the seam

### 3433-chfi3d-rim-piece-shorter-than-a-step-between-a-seam-and-a-notch

The rim is two edges: from the notch's far vertex the long way round to the
cone's seam, and a sliver of 3e-5 (on the frustum of 2 to 1) from the seam
to the notch's near vertex. The rim's rounding is a torus
(ChFiKPart, plane and cone) split where its contact on the cone crosses the
seam: piece P, the torus from the far vertex up to the seam, and the end
piece E past the seam up to where its contacts meet the notch's wall and
the notch's edge on the top, 0.0035 along the spine. E's own torus has its
parameters starting at the seam.

The first wrong point is the corner at the notch's near vertex
(`ChFi3d_FilBuilder::PerformTwoCorner`, the bevel of the rim's and the
notch's roundings). Their contacts on the top cross 0.086 rad back from the
seam, on P; the corner looked for the crossing on the end piece E only
(`ChFi3d_IsInFront`), found it on E's contact circle at 6.187, the crossing
taken round E's period (-0.096 before E's start), and cut E's face from
there: a face round nearly the whole torus, the top's wire twisted, an
invalid solid taking less than the rounding does with the notch away. With
the notch turned away from the seam, E (from the seam to the notch) holds
the crossing itself and the same corner builds.

Now (`AnalyticAcrossSeamAtEnd`, after the walk, before the corners, where
`WalkedAcrossSeamAtEnd` does not apply): where the end piece E of a
rounding's stripe follows an analytic piece P at a section whose point on
one side lies on a seam of that side's face (an edge the face uses on both
sides) and on the other on no edge, the same two faces, and E's stretch
along the spine up to the spine's end is shorter than a quarter of the
blend's width (its run past the end, up to the faces there, not counted),
P's surface and its contacts are carried on to E's end: E's end points lie
on P's contact curves run on past P's end (within ten times the 3d
tolerance). That is split back four widths into P (at most half of P) at one
section of P's surface into two pieces on it, as `WalkedAcrossSeamAtEnd`
splits its walk: one with P's other end, one with E's end, the crossing of
the seam inside it (`ChFiDS_SurfData::SetSeamCrossing`, its contact on the
cone split at the seam into two curves, each p-curve in the face's period).
The corner then finds the crossing on the end piece's torus within its run
and builds as with the notch away.

Chamfers were left out at first: with the notch further from the seam the
corner seemed to lose the notch's bevel. Traced by mitcad#3573 below; the
step now takes chamfers too.

## mitcad#3573: chamfers, and the join over the notch

A cone frustum of 25 to 10 over 50 with a notch of 1.2 (10 deep) centred on
its top's rim, the rim and the notch's edge chamfered 2 across the top and
1 down (`mitcadchamf`), the notch's near side `clear` along the rim from
the seam; the exact mitre is the whole rim chamfered with the notch and its
countersink (a cone from 1.2 at z = 49 to 3.2 at z = 50) cut out:
50951.7422 at every place of the notch (OCCT lab case
`3573-cone-notch-chamfer-and-hollowed-items-beside-the-seam`).

| notch | chain without the patch | with chamfers taken by the step | now |
|---|---|---|---|
| 6e-4 past the seam (the corpus' S9922 family) | fails | 50951.7422, valid | 50951.7422, valid |
| 1e-5, 1e-4, 1e-3 clear | fails | 50951.7422, valid | 50951.7422, valid |
| 0.01, 0.1 clear | fails | 50954.5397, valid (2.80 too large) | 50951.7422, valid |
| 0.5 clear | invalid solid, 51163.97 | 50954.5398, valid (2.80 too large) | 50951.7422, valid |
| 1 clear | invalid solid, 50783.80 | invalid solid, 50783.80 | invalid solid, 50783.80 |
| 3 clear | 50951.7422, valid | 50951.7422, valid | 50951.7422, valid |

The rim's bevel past the seam is a cone of its own (ChFiKPart) up to the
notch's wall; the corner of the two bevels looks for their contacts'
crossing on the top on that piece, 0.16 rad back from the seam, on the
piece before it, and fails, as the roundings' corner did. With the step
for chamfers the corner builds. With the notch 0.01 to 0.5 from the seam
the solid then came out valid and 2.80 too large: exactly the rim
chamfered alone (50954.5397), the notch's bevel missing. Traced
(MITCAD_TRACE_FILLET_WALK and the builder's stages): no corner at the
notch's vertices was computed at all; after the walk,
`JoinOverNarrowFaces` (patch 0700, mitcad#2970's two ends of one stripe
over the narrow face between them) joined the rim's two ends over the
notch, its wall taken as the narrow face, and dropped the notch's stripe as
lying under the joined blend: its edges lie on the notch's wall and the
top between the two vertices, and that was all it checked. Its edge does
lie in the region of the top the rim's bevel takes away (the notch reaches
1.2 into the rim's 2), but its own bevel is 2 wide and its contact on the
top runs out to radius 6.8, past the rim's contact at 8. With the notch
1e-3 or less from the seam the join's own computation did not succeed and
the corners were made, exactly.

Now, where one of the two ends' pieces was carried across the seam of its
face onto the end (it carries the crossing of the seam), a stripe counts as
under the joined blend only where its contact on the common face (five
points of each piece) lies on the side of the two ends' contacts on that
face toward their contacts on the notched face, the side the joined blend
takes away (`contactUnder` in `ChFi3d_Builder::JoinOverNarrowFaces`);
otherwise it is one of the other stripes at the vertices, the ends are not
joined and get their corners, as the same body does with the notch away
from the seam. The step carries the piece across the seam for that end's
corner; joining the end over the notch instead dropped the blend the corner
is for. Elsewhere the join is as it was: the check on all joins changed
three lab cases whose accepted result is the rim's blend with the notch cut
out, the notch's own blend dropped because its edge lies inside the rim's
blend (2970's notched ring, 3172's plate rounded and chamfered at its
notch, 3304's sphere cap chamfered with the notch away from the seam) and
made 3433's plate with the notch away invalid. Those cases and the cone's
mitre (3427, 3470) are two readings of a notch whose edge lies inside the
rim's blend; which one a body gets depends on whether the join over the
notch succeeds there, not on the seam (noted, not changed here).

Roundings of the same body (1.5, the notch turned 1 rad away taking
15.890586): 1e-4 to 0.1 clear take the same; 0.5 and 1 clear are invalid
solids with and without the patch (MitCad refuses them). With the notch
about 0.4 of the blend's width from the seam (chamfer, 1 clear) or 0.25
(rounding, 0.5 clear) the corner's crossing lies on the piece before the
seam while the piece past it is too long for the step; not traced
further.

## The cone items hollowed first (S4353, S7588)

Both items hollow the frustum to a closed void first (the wall 0.06 on the
tall tip, 0.12 on the frustum of 2 to 1), then cut a notch whose radius
equals the wall's thickness, centred on the rim. The 3433 lab rows above
left the hollow out. Rebuilt in DRAW (the void as the cone offset in by the
wall, cut out; lab case
`3573-cone-notch-chamfer-and-hollowed-items-beside-the-seam`):

- The notch opens the void: the hollow body is two shells, the notched one
  shell. On the tall tip the notch reaches in to radius 0.44 and the void,
  under its ceiling 0.06 below the top, out to 0.44015 (the cone's taper),
  so a slit joins the notch to the void all the way down from the ceiling;
  at the slit the notch's wall is only the 0.06 between the top and the
  ceiling.
- S4353 (rounded 0.07, wider than that 0.06): fails with the notch beside
  the seam and with it turned 0.3 rad away alike; rounded 0.05 it builds
  both ways (0.001667 taken, as without the hollow), and without the
  hollow 0.07 builds. The refusal is the rounding running into the void
  through the slit, not the seam: MitCad's message names the void's faces
  it cannot meet. A geometric limit of the item, not a fault.
- S7588 (rounded 0.14 on the top's 0.12 above the void): beside the seam
  one valid solid with no self-intersection (bopcheck) taking 0.01294, as
  without the hollow; turned away it fails, with and without the patch
  (not traced); rounded 0.1 both build.
- On the chain without the patch S7588's rounding beside the seam is an
  invalid, self-intersecting solid (0.03897 taken; rounded 0.1: 0.005322,
  invalid), as without the hollow: the seam step makes it, the void apart.
  S4353 is the same with and without the patch.

## Not solved

- **The spline plate and the small spline outlines** (S0535, S5996, S7772,
  S7922; S0175, S5862): the side face is the extrusion of a clamped
  B-spline, closed but not periodic, and the rim's rounding is walked, not
  analytic. On the chain with this patch, the plate with the notch 2e-5
  from the closing point: the walk from the notch's far vertex ends on the
  side's seam at guide 2104.07001 (the spine ends at 2104.07005); the next
  piece, from the seam, walks one point ("the walk drags") and the path
  fails ("CallPerformSurf : Path failed!"). The first wrong point and what
  is needed are as traced for mitcad#3443 in
  [notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md#traced-further-mitcad3443):
  the short piece kept from its first walk in `ComputeData`, the walk across
  the seam of a closed, non-periodic surface in `WalkedAcrossSeamAtEnd` and
  in port patch 2970's join over the notch, the join's guide sampled from
  the end piece and the one before it. Traced further in mitcad#3576's
  second round (the end piece's second walk in `ComputeData`, and where
  keeping its first walk leads):
  [notched-plate-rim-and-cap-3172.md](notched-plate-rim-and-cap-3172.md#the-top-loop-at-the-closing-point-traced-further-mitcad3576-second-round).
- **The variable-radius cone** (S8416, 56 at the seam rising to 112
  opposite): a variable rounding is walked, not analytic, so this step does
  not apply; the variable rims beside a cylinder's seam fail alike
  (mitcad#3484, `3484-variable-rim-beside-cylinder-seam`). Not traced here.
  The item also hollows the body first (48 walls, a notch of 48 radius): by
  the same arithmetic as S4353 below (not built here) the notch reaches in
  to radius 352 and the void, under its ceiling, out to 364, so the notch
  opens the void, and the rounding (56 to 112) is wider than the notch's
  wall left above the ceiling.
- **The notch about 0.4 of the blend's width from the seam**: above
  (mitcad#3573), invalid with and without the patch.

## Reports and tests

- `geometry.port.3433`
  (`geometry/tests/port/p3433-cone-rim-rounded-beside-its-seam.cpp`):
  the frustum of 2 to 1 rounded 0.1 and 0.14 and the frustum of 3 to 0.5
  over 1000 rounded 0.07, the notch 1e-4 from the seam, one valid solid
  each, the volume taken within 1e-5 of the notch turned 0.3 rad away.
  With mitcad#3573 also the frustum of 25 to 10 with the notch of 1.2
  1e-4, 0.1 and 0.5 clear of the seam, its rim and the notch's edge
  chamfered 2 across and 1 down: one valid solid each, the exact mitre's
  volume within 1e-6.
- `cli.fillet_cone_rim_beside_seam_sliver`: the frustum of 2 to 1 with the
  notch 1e-4 from the seam rounded 0.1 with MitCad's commands, ok, the same
  volume as the frustum with the notch turned away.
- `cli.chamfer_cone_rim_and_notch_clear_of_the_seam` (mitcad#3573): the
  frustum of 25 to 10 with the notch 1e-4 and 0.1 clear of the seam,
  chamfered 2 across the top and 1 down with MitCad's commands: ok, the
  exact mitre's volume 50951.7422.
- OCCT lab case `3573-cone-notch-chamfer-and-hollowed-items-beside-the-seam`:
  the chamfer table and the hollowed items above.
- OCCT lab case `3433-rim-sliver-between-seam-and-notch`: the table above,
  the plate at its closing point (failing as before), a chamfered cone
  (failing as before); the before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3433).
