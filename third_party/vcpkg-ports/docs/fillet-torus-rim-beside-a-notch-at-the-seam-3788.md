<!-- SPDX-License-Identifier: MIT -->
# A torus' rim rounded beside a notch at the seam (3788)

mitcad#3788, the follow-up of
[3757](fillet-thin-torus-rim-beside-a-notch-3757.md#not-solved): the thin
tori (500 and 0.5) with the notch 1e-5 or 2e-5 clear of the torus' seam,
and the small torus (1.8 and 0.6) of the stress corpus' seam family, both
still refused after patch 3757. Back to the [port's README](../README.md).

## The thin torus with the notch at the seam

The upper half of a torus of 500 and 0.5, a notch of 0.06 centred on the
outer rim, its near side 1e-5 (or 2e-5) clear of the seam: the notch's near
vertex lies within the vertex tolerance of the seam's vertex, and the BOP
merged them, so the rim is one edge from the notch's far vertex round to
the seam's vertex. Rounded 0.05: the outer rim alone, with the notch's edge
on the flat face, and both rims with the notch's edge.

Traced in the OCCT lab (MITCAD_TRACE_FILLET_WALK and prints in the walk,
`ComputeData` and the corner dispatch), on dev's chain with patch 3757:

- The rim's walk runs from the notch's far vertex round the ring to the seam,
  which is the spine's end (w = 3144.61424). Its contact on the torus there
  lies on the seam, on the flat face inside the face.
- The piece past the seam (the walk on past the spine's end, from the seam)
  failed: "the walk drags". At the contact's height (z = 0.0556) the notch
  wall's edge lies 8.7e-5 past the seam along the guide, 1.8e-7 in the
  torus' u, under the classification's tolerance in u (2e-7).
  - With the rim alone (guide tolerance 1e-4) the first walk of that piece
    was right: two points, from the seam to the wall's edge (w 3144.614327),
    its end on that edge. Two points are fewer than `ComputeData` wants, so
    it walked again with a fifth of that step and a guide tolerance of
    3.6e-6. Every step's end then lay on the seam or the wall's edge within
    the tolerance (classified ON), each was halved until the step was below
    the guide's tolerance, and the walk ended at its first point: the walk
    dragged, and the piece was lost.
  - With the notch's edge rounded too (the guide tolerance 9.4e-6) the
    first walk had no second point: the step that first left the face (OUT
    past the wall at u 2.95e-7, a step of 1.5e-4) was not yet the last step
    the guide's tolerance allows (2 * 9.4e-6), and halved it ended ON
    (u 1.5e-7), never OUT again, so the reframing onto the wall's edge that
    the walk takes on the last such step (port patch 1802's rule, mitcad#2018, in
    `BRepBlend_Walking::InternalPerform`) never came.
- Without the piece past the seam the stripe ended at the seam with its
  contact on the flat face inside the face; the end corner
  (`PerformOneCorner`, then `PerformIntersectionAtEnd`, both wanting both
  contacts on arcs) went to `PerformMoreThreeCorner`, which met the seam's
  edge twice ("an edge met twice in the parsing of edges and faces").

With the piece kept, its end lies on the wall's edge and the walk on
carries the contact on the flat face to the notch's edge (as with the notch
away from the seam); patch 3304's `WalkedAcrossSeamAtEnd` then walks the
piece before the seam and this one again as one blend across the seam, and
the corner is the one of the notch away from the seam.

| rounded (DRAW, `mitcadblend`) | before | with the patch | the notch 0.4 from the seam (3757) |
|---|---|---|---|
| the outer rim, 1e-5 or 2e-5 clear | fails (an edge met twice) | valid, 1.99557 taken | 1.99556 |
| the outer rim and the notch's edge | fails | valid, 1.99566 | 1.99566 |
| both rims and the notch's edge | fails | valid, 3.98744 | 3.98743 |

## 3788-chfi3d-rim-stripe-ending-at-a-torus-seam-beside-a-notch

- `ChFi3d_Builder::ComputeData` (the walk of one piece): a walk from the
  start of a piece on the seam of a face closed round its periodic surface
  (the piece past a seam) that reached an arc in fewer points than wanted
  keeps its step and guide tolerance. Where the walk again with shorter
  steps drags, the first walk is made again and kept. (Only for such a
  piece: patch 3304 joins it to the piece before the seam. Kept on a spline
  plate's side closed by a seam, not periodic, the short piece stayed on
  its own and the lab's cases 3433 and 3739 gave invalid solids instead of
  failing.)
- `BRepBlend_Walking::InternalPerform`: the first step that leaves one face
  (the other contact inside its face) is also taken as the last step where
  the contact that left moved less than twice the classification's
  tolerance in that face's parameters: halved, it would end on the face's
  boundary within that tolerance, not past it. The walk reframes it onto
  the arc it crossed, as on the last step the guide's tolerance allows
  (patch 1802); a reframing at the first point itself is still halved.

## The small torus (S3652, S9202, S9875)

The upper half of a torus of 1.8 and 0.6 with a notch of 0.07 on the outer
rim, both rims and the notch's edge rounded:

| item | notch | rounding | before | with the patch | reference |
|---|---|---|---|---|---|
| S3652 | 1e-5 over the seam | 0.06 | invalid, -0.782789 taken | valid, 0.0206999 | 0.0206997 with the notch away |
| S9202, S9875 | 1e-4 clear | 0.084 | fails | valid, 0.0437211 | 0.0434492 (see below) |

S3652 is the thin tori's fault: the same piece past the seam lost in the
walk, now kept. S3652's own script also cuts a hole on the centre circle at
the seam, away from the rims.

### Not solved: the small torus rounded 0.084 beside the seam

(Solved by port patch 3816, mitcad#3816:
[fillet-torus-rim-consuming-a-notch-edge-at-the-seam-3816.md](fillet-torus-rim-consuming-a-notch-edge-at-the-seam-3816.md).
The first deviation traced there is the join of the rim's two ends over the
notch, refused for an end carried across the seam; the trace below stands
as it was found.)

With a rounding of 0.084 the contact on the flat face (2.316 from the axis)
runs inside the notch's reach (2.33): the notch's edge lies wholly inside the
rim's rounded band and is consumed by it, and the contact on the flat face
never meets an edge at the notch's vertices. With the notch 0.2 or more from
the seam the loop builds and takes 0.0434492 to 0.0434496, the volume of the
rims rounded first and the notch cut afterwards (0.0434492). With the notch
0.05, 1e-2 or 1e-3 from the seam it builds valid but takes 0.0437211, 2.7e-4
too much, on dev before this patch as well; with this patch the notch 1e-4
from the seam (S9202, S9875) builds the same way. The result has an extra
blend face (area 0.031) standing in the notch up to z = 0.143 and the notch
wall cut down to z = 0.084; the rim alone 1e-2 from the seam is an invalid
solid (5.01873 taken).

The first deviation is patch 3304's `WalkedAcrossSeamAtEnd`: the end piece
past the seam (0.0105 long with the notch 1e-2 clear) ends with its contact
on the flat face inside the face, and the piece before the seam and it are
walked again as one blend across the seam. Not joining them where the end
piece's contact ends inside its face (tried in the lab) makes the notch 0.05
from the seam right (0.0434492), but 1e-2 and 1e-4 then give invalid solids
(4.99541 and -1.13251 taken): the short end piece cannot stay on its own.
Needed: the joined blend's end where its contact on the flat face ends
inside the face (no edge to end on) cut as the notch away from the seam is,
with the notch's consumed edge dropped. Left for a follow-up.

## Reports and tests

- `geometry.port.3788`
  (`geometry/tests/port/p3788-torus-rim-rounded-beside-a-notch-at-the-seam.cpp`):
  the thin half torus with the notch 1e-5 and 2e-5 clear of the seam, the
  outer rim, the rim and the notch's edge, both rims and the notch's edge;
  the small half torus with the notch 1e-5 over the seam, both rims and the
  notch's edge rounded 0.06: one valid solid each, the volume within 2e-4
  of the notch turned 0.3 rad away.
- `cli.fillet_thin_torus_rims_and_notch_beside_the_seam` and
  `cli.fillet_small_torus_rims_and_notch_over_the_seam`: the stress corpus'
  S7982 and S3652 with MitCad's commands, ok, the lab's volumes.
- OCCT lab case `3788-thin-and-small-torus-rim-beside-the-seam`: the rows
  above, with the reference volume (the rims rounded first, the notch cut
  afterwards) for each torus. The before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3788).
