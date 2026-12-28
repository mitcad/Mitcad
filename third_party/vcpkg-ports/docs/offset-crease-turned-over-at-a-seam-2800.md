<!-- SPDX-License-Identifier: MIT -->
# A crease's short edge turned over at a cone's seam, and a seam met on its second pcurve (2800)

mitcad#2800, follow-up of mitcad#2631
([offset-boss-rib-section-piece-2631.md](offset-boss-rib-section-piece-2631.md)).
Back to the [port's README](../README.md).

## Overview

- **2800** makes the offset of a drafted boss's wall moved into the
  material beside a rib whose side passes just beside the cone's seam come
  out right with the intersection join: the two images of the boss's foot,
  split at the seam, that overlap after the short one turned over are one
  arc between their far ends; and an edge closed on a face (its seam) is
  intersected in 2D on both its pcurves.

## The case

The plate of patch 2631's case: a boss drafted 2 degrees (radius 3 at its
foot, 10 high, its seam at +x) on a plate 40 x 40 x 2, with one rib 0.9
thick and 7 high (from 1.5 to 6 out from the axis), its sides drafted 1
degree, at an angle about the axis. The boss's wall alone moved 0.6 in
(Skin, the intersection join, every other face 0), as Offset Face moves
it. Expected: the volume of the same body built with the cone shrunk 0.6
along its normal, 3375.83 mm3.

A rib at 10 degrees: its side nearer the seam meets the cone 1.4 degrees
past the seam. The boss's foot (the crease between the plate's top and the
cone) is two edges, split at the vertex where the seam meets it: a long arc
round the free side of the boss and a short one from the seam to the rib's
side. With the cone shrunk to radius 2.4 at its foot, the rib's side meets
it 0.8 degrees on the other side of the seam, and crosses the seam 2.92
above the plate.

The first point where the offset deviates from the expected body is the
image of that short arc. Each arc's image is trimmed on its own copy of
the foot circle (`TrimEdges`, `TrimEdge`): the long arc's from the rib's
other side (20.8 degrees) to the seam's vertex, right as far as it goes;
the short arc's between the seam's vertex (0 degrees) and the rib's side
(359.2 degrees). Its run of arcs over the original edge (`TrimOverOrigins`,
patch 2050) found none, since the arc turned over, and the range from the
smallest to the largest parameter took 359.2 degrees round, over the long
arc's image. The boss's foot came out as two overlapping arcs through the
seam's vertex, the cone's wire crossing itself, and the offset an open
shell of 3386.47 mm3 (9 degrees: 3387.53).

With the rib at 350 degrees (its other side 0.8 degrees past the seam) the
foot is the same; besides, the rib's side cuts the cone's offset on the
seam at the second of the seam's two pcurves (u = 2 pi). The 2D
intersection of the cone's edges (`BRepOffset_Inter2d::Compute`,
`EdgeInter`) took each edge's first pcurve only (u = 0), found no point,
and the seam was not split there: the cone's offset closed its foot loop
across the seam and a loop of the seam alone (3419.81 mm3, an
unorientable shell).

## 2800: the turned-over piece and the seam's second pcurve

### 2800-brepoffset-turned-over-piece-of-a-crease-and-seam-met-on-its-second-pcurve

- `TrimEdges` ends with `MergeOverlappingPiecesOfPeriodicCurves`: two
  trimmed pieces of one periodic curve that share one end, overlap by more
  than a thousandth of the period, and have the far end of one inside the
  other are one arc between their far ends without the shared vertex. The
  shorter piece is trimmed to it (its vertices in AsDes too), the other one
  leaves the faces, and the original edges whose image it was get the kept
  piece (Build, the edges' origins). Images of two edges never overlap in
  a valid offset, so nothing else changes.
- `EdgeInter` intersects both pcurves of an edge closed on the face (and
  both of the other edge where that one is closed); the points found on
  either are one list, doubles removed as before.

## The cases

| Rib (in, 0.6) | Expected | Before | After |
|---|---|---|---|
| 0, 4, 6, 11 to 30, 345, 348, 355 degrees | 3375.83 | 3375.83, valid | 3375.83, valid |
| 9 degrees | 3375.83 | 3387.53, invalid | 3375.83, valid |
| 10 degrees | 3375.83 | 3386.47, invalid | 3375.83, valid |
| 350 degrees | 3375.83 | 3419.81, invalid | 3375.83, valid |
| 8 degrees | 3375.83 | 163.50, invalid | 163.50, invalid |
| 352 degrees | 3375.83 | none | none |

Outward (0.6 out) every angle tried (0, 4, 9 to 12, 20, 350, 355) gives
3582.43, valid, before and after, except 6 degrees: invalid before (3483.92)
and after (3540.77). That is a fault of the outward offset that patch 2631
did not cover, not this one's. 8 degrees out did not finish within the
lab's 15 minutes (not tried further).

Not covered by this patch, its cause: the rib at 8 degrees (352 mirrored). Its side
crosses the seam 2.58 above the plate in the original body, so the seam's
lower end lies on the rib's side; shrunk, the side meets the seam only
9.2 above the plate, above the rib's top (7). The image of the rib top's
edge on the cone (a circle at height 7) then runs across the seam, from
-0.75 to 16.7 degrees, with no vertex at the seam (the original arc lay at
1.2 to 14.8 degrees): `TrimEdge`'s cut across the origin needs a vertex
there (patch 2050), and without it the range from the smallest to the
largest parameter took the other 343 degrees of the circle. The seam's own
image is trimmed from the side's crossing at 9.2 instead of from the rib's
top. What would be needed: where the run of arcs over an edge crosses the
curve's origin without a vertex there, a vertex at the origin, put on the
seam's image too, and the seam's image trimmed there (its original lower
end left the face).

Port patch 6643 makes that end
([opencascade-patch-tests.md, section 6643](opencascade-patch-tests.md#6643)):
8 and 352 degrees give 3375.83, valid, and 6 degrees outward 3582.43, valid.

## Reports and tests

- `geometry.port.2800`
  ([p2800-overlapping-pieces-of-a-periodic-crease-merged.cpp](../../../geometry/tests/port/p2800-overlapping-pieces-of-a-periodic-crease-merged.cpp)),
  OCCT alone: the rib at 9, 10 and 350 degrees, 0.6 in, each one valid
  solid of the volume of the body built with the cone shrunk.
- OCCT lab case `2800-boss-wall-in-rib-past-the-seam`; of the shared set
  (75 cases) only it and `2631-drafted-boss-ribs-wall-out` (its rib10-in)
  differ. OCCT's offset group: 683 same, 130 failing in both, nothing
  fixed, broken or changed.
- [opencascade-patch-tests.md, section 2800](opencascade-patch-tests.md#2800).
