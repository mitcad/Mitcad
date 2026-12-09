<!-- SPDX-License-Identifier: MIT -->
# A torus' rim rounding consuming a notch's edge beside the seam (3816)

mitcad#3816, the follow-up of
[3788](fillet-torus-rim-beside-a-notch-at-the-seam-3788.md#not-solved-the-small-torus-rounded-0084-beside-the-seam):
the small torus of the stress corpus' seam family rounded 0.084 with the
notch 1e-4 clear of the seam (S9202, S9875) built a valid solid since patch
3788 but took 0.6 % too much, as the notch 1e-3 to 0.05 from the seam
already did. Back to the [port's README](../README.md).

## The case

The upper half of a torus of 1.8 and 0.6 (DRAW's `ptorus`, MitCad's Torus:
the seam meridian at +x), a notch of 0.07 (a cylinder) centred on the outer
rim of the flat face, its near side `gap` along the rim from the seam, both
rims and the notch's edge on the flat face rounded 0.084. The rim's rounding
meets the flat face 2.316 from the axis, inside the notch's reach (2.33): the
notch's edge lies wholly in the rim's rounded band. With the notch 0.3 rad
away from the seam the rim's two ends are joined over the notch
(`JoinOverNarrowFaces`, port patch 0700, mitcad#2970) and the notch's own
rounding is dropped as lying under the joined blend: 0.0434495 taken, the
volume of the rims rounded first and the notch cut afterwards (0.0434492).

## Traced

In the OCCT lab (prints in `JoinOverNarrowFaces` and
`JoinOverNarrowFaceFrom`) on dev's chain:

- The rim's walk is split where its contact on the torus crosses the seam,
  `gap` before the rim's end at the notch's near vertex; patch 3304's
  `WalkedAcrossSeamAtEnd` walks the piece before the seam and the short end
  piece past it again as one blend, split back four widths, the end piece
  carrying the crossing of the seam (`ChFiDS_SurfData::SetSeamCrossing`).
- `JoinOverNarrowFaces` then found the rim's two ends and the notch's
  stripe under the ball as with the notch away, but patch 3433's check for
  an end carried across a seam (mitcad#3573: a stripe counts as under the
  joined blend only where its contact on the flat face lies on the joined
  blend's side) found the notch's rounding's contact reaching 0.07 past the
  rim's (to 2.246 from the axis), took it for another stripe at the vertices
  and refused the join. The corners were made with the notch's rounding:
  an extra blend face standing in the notch, the notch's wall cut down to
  the rounding's height, 0.0437211 taken.
- That check was made for a cone's rim chamfered beside its seam, an
  analytic piece carried across the seam by `AnalyticAcrossSeamAtEnd`: the
  same body with the notch away gets its corners (no join), and joining the
  carried end dropped the notch's bevel. A walked rim (the torus') is split
  at the seam wherever the notch lies, and with the notch away its two ends
  are joined over the notch: the check does not hold there.
- With the check left to analytic pieces, the notch 0.05 from the seam
  joined right (0.0434492). With 1e-2, 1e-3 and 1e-4 the join's walk starts
  four radii before the carried end, beyond the seam (the contact on the
  torus at u = -0.136 on the torus' surface unbounded), and runs over the
  notch to the far end (u = 0.08): its first piece's contact crossed the
  seam at u = 0 with no crossing recorded, and the solid was invalid
  (-1.13291 taken). With the notch 0.05 from the seam the walk ran from the
  far end and met the carried end at u = 0.0027, just short of the seam.

## 3816-chfi3d-rim-rounding-across-a-torus-seam-consuming-a-notch-edge

- `ChFi3d_Builder::JoinOverNarrowFaces`: patch 3433's check of the stripes
  under the joined blend by their contact applies only where an end piece
  was carried across the seam by `AnalyticAcrossSeamAtEnd` (its surface a
  torus, sphere, cylinder, cone or plane), not by `WalkedAcrossSeamAtEnd`,
  and for chamfers always, as before. A chamfer's notch bevel stands past
  the rim's bevel and the bodies get their corners and the mitre (the
  cone's, mitcad#3573, and the thin half torus of 500 and 0.5 chamfered
  0.05 and 0.1, the notch 1e-5 from the seam, S2546). Without the check
  for chamfers that thin torus' join over the notch was tried: its walk ran
  300 to 550 s before it failed, and the corners came out as before
  (1217.02002, the exact mitre), so MitCad's test of it timed out; with
  the check 80 to 150 ms, as on dev (the notch turned 0.4 rad away: 0.2 s).
- `ChFi3d_Builder::JoinOverNarrowFaceFrom`: where an end piece carries the
  crossing of the notched face's seam, each piece of the join's walk whose
  contact on that face crosses the seam carries the crossing in turn, at
  the parameter where it crosses, with the end piece's points on the seam
  moved there (their order as the contact crosses) and each part's move
  into the face's period (`ChFi3d_CarrySeamCrossing`); a piece within one
  period is moved into the face's own. A contact crossing the seam more than
  once, or a crossing that cannot be placed on the seam, fails the join.

| rounded (DRAW, `mitcadblend`) | notch from the seam | before | with the patch |
|---|---|---|---|
| both rims and the notch's edge | 1e-4 (S9202, S9875) | valid, 0.0437211 | valid, 0.0434493 |
| the same | 1e-3 | valid, 0.0437211 | valid, 0.0434493 |
| the same | 1e-2 | valid, 0.0437211 | valid, 0.0434493 |
| the same | 0.05 | valid, 0.0437211 | valid, 0.0434492 |
| the same | 0.3 rad away | valid, 0.0434495 | valid, 0.0434495 |
| the outer rim and the notch's edge | 1e-4 to 0.05 | valid, 0.0289012 | valid, 0.0286293 to 0.0286294 |
| the same | 0.3 rad away | valid, 0.0286296 | valid, 0.0286296 |

The reference, the rims rounded first and the notch cut afterwards, takes
0.0434492. The results beside the seam lie within 1.3e-7 (3e-6 relative) of
it and within 2.5e-7 (6e-6 relative) of the notch turned 0.3 rad away; the
notch-away results themselves vary by about that much with the notch's
place (0.0434492 to 0.0434496, [3788's notes](fillet-torus-rim-beside-a-notch-at-the-seam-3788.md#not-solved-the-small-torus-rounded-0084-beside-the-seam)),
the walked blend's approximation.

## Reports and tests

- `geometry.port.3816`
  (`geometry/tests/port/p3816-torus-rim-rounding-across-the-seam-consuming-a-notch-edge.cpp`):
  the small half torus with the notch 1e-4, 1e-3, 1e-2 and 0.05 clear of
  the seam, both rims and the notch's edge rounded 0.084: one valid solid
  each, the volume taken within 2e-5 of the notch turned 0.3 rad away.
- `cli.fillet_small_torus_rims_and_notch_edge_consumed_beside_the_seam`:
  the stress corpus' S9202 and S9875 (the same commands) with MitCad's
  commands, ok, the lab's volume.
- OCCT lab case `3816-small-torus-rim-consuming-a-notch-edge-at-the-seam`:
  the rows above and the reference. Of the lab's shared set (180 cases)
  only the rows of this body in 3304's and 3788's cases change (0.0437211
  to 0.0434507 and 0.0434493), besides 3638-offset-arc-join-volume's edge
  order, which varies from run to run; OCCT's blend and chamfer groups
  give nothing fixed or broken (754 cases). The before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3816).
