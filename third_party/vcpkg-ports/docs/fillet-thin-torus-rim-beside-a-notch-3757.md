<!-- SPDX-License-Identifier: MIT -->
# A thin torus' rim rounded beside a notch, and the tori left at the seam (3757)

mitcad#3757, the follow-up of
[3484](fillet-rim-and-notch-wall-beside-a-torus-seam-3484.md#not-solved):
the thin tori (500 and 0.5) and the small torus (1.8 and 0.6) of the stress
corpus' seam family, both still refused on dev after patch 3484. Back to
the [port's README](../README.md).

## The thin torus with the notch away from the seam

The upper half of a torus of 500 and 0.5 (1001 across, a section of 1), a
notch of 0.06 centred on the outer rim with its near side 0.4 along the rim
from the torus' seam; the outer rim rounded 0.05, alone, with the notch's
edge on the flat face, and with the inner rim too. The rim is two edges,
split at the seam's vertex: from the notch's far vertex (y = 0.52) round to
the seam, and from the seam to the notch's near vertex (y = 0.4).

Traced in the OCCT lab (MITCAD_TRACE_FILLET_WALK and prints in the walk and
the end corners), on dev's chain with patch 3484:

| rounded (DRAW, `mitcadblend`) | before | with the patch |
|---|---|---|
| the outer rim | fails at both of the notch's vertices | valid, 1.99556 taken |
| the outer rim and the notch's edge | invalid, 1.9962 taken | valid, 1.99566 |
| both rims and the notch's edge | invalid, 3.98797 | valid, 3.98743 |

The first deviation is the rim's walk, not the corner. It starts 6.06
along the guide from the notch's far vertex and walks back towards it in
steps of up to 78 (the guide is 3144 long). The step from w = 1.146 (the
torus contact at u = 0.0033) to w = -6.22 (u = -0.0112) went over the notch
(its walls at u = 1.04e-3 and 8.0e-4 at the contact's height) and over the
seam (u = 0). Its end on the torus lay outside the face, beyond the seam;
on the flat face it lay inside, past the notch. The check of mitcad#2970
(`BRepBlend_StepOverCut`: a step whose segment crosses the face's arcs and
runs outside between two of the crossings is too large) applied only where
both ends lie inside their faces, so the step was taken, and the reframing
onto the torus face's arcs (`ArcToRecadre`: the first of the face's arcs,
in their order, that the segment crosses, at that arc's crossing nearest
the step's end) put the contact on
the notch wall's edge at the near side, y = 0.400. The rounding's piece
then ran from the near wall the long way round to the seam, through the
notch: at the notch's far vertex its end lay at the near wall (the end
corner: `Standard_NoSuchObject`), at the near vertex the corner found
"fillets have too big radiuses".

## 3757-brepblend-step-leaving-a-face-over-a-cut-out

`BRepBlend_Walking::InternalPerform` applies the check of a step over a
cut-out also where the step's end lies outside one face or both (not on
an arc): its segment left the face, ran outside, came back in, and only
then left for its end. Such a step is too large and halved, until it ends
in the cut-out, where the contact leaves the face across the cut-out's near
edge as before. A step that leaves its face across one edge has a single
crossing and is taken as before.

## The chamfered thin torus beside the seam (S2546)

The lab's shared set changed in one more row: the stress corpus' S2546 (the
same thin half torus, the notch 1e-5 clear of the seam, both rims and the
notch's edge chamfered 0.05 on the flat face and 0.1 on the other face; lab
case `3470-cone-torus-and-plate-rims-chamfered-beside-the-seam`) failed
without the patch and builds with it: one valid solid of 1217.02002, its
part near the notch 0.05690337841 against the exact mitred 0.05690337403.
Not traced further (the patch's change is the only one between the two
builds); [3470's note](chamfer-cone-rim-beside-the-seam-and-across-a-notch-3470.md)
had it failing on dev.

## Not solved

(Followed up in mitcad#3788,
[fillet-torus-rim-beside-a-notch-at-the-seam-3788.md](fillet-torus-rim-beside-a-notch-at-the-seam-3788.md):
the thin tori beside the seam and the small torus over it build with patch
3788; the first deviation was the walk of the piece past the seam, lost
before the end corner. The small torus rounded 0.084 beside the seam is
traced there, not solved.)

- **The thin tori beside the seam** (the notch 1e-5 or 2e-5 clear of the
  seam; S1100, S6242, S7982 with a neck, a bent tube or a sphere joined at
  the seam besides): still refused. The notch's near vertex on the rim lies
  within the vertex tolerance (1e-5) of the seam's vertex, and the BOP
  merged them: the rim is one edge from the notch's far vertex round to
  that vertex. The walk reaches the seam; the piece past it fails ("the
  walk drags", one point). At the contact's height on the torus
  (z = 0.0556) the notch's near wall lies 9e-5 past the seam, 1.8e-7 in the
  torus' u, below the classification's tolerance in u (2e-7): every step
  past the seam ends on the seam's arc or past the wall, never inside the
  face, and the one step taken is reframed onto the wall's edge at the
  piece's own start. The stripe then ends at the seam with its contact on
  the torus on the seam's edge and its contact on the flat face inside the
  face, 0.0317 short of the notch's edge, and the end corner, taken through
  `PerformIntersectionAtEnd` to `PerformMoreThreeCorner`, meets the seam's
  edge twice ("an edge met twice"). Needed: where the contact on the
  seam's face meets another edge of that face at the seam within the
  tolerance, the stripe's end taken as on that edge, its other contact
  carried on to its own edge, and the end cut by the notch's cylinder
  across the seam (the piece past the seam built as patch 3304's
  `WalkedAcrossSeamAtEnd` builds one, without a walked end piece).
- **The small torus** (1.8 and 0.6; S3652, S9202, S9875): unchanged by
  this patch: over the seam an inside-out solid (-0.782789 taken), 1e-4
  clear of it the rim fails; with the notch away both build (0.0206997,
  0.0434495), as before. The same family as the thin tori beside the seam
  (the contact on the torus crosses the seam 5e-5 before the notch's
  wall), traced in
  [3304's third round](fillet-rim-beside-a-seam-3304.md#third-round-what-is-left-traced-mitcad3484).

## Reports and tests

- `geometry.port.3757`
  (`geometry/tests/port/p3757-thin-torus-rim-beside-a-notch.cpp`): the
  thin half torus with the notch 0.4 from the seam, the outer rim, the rim
  and the notch's edge, both rims and the notch's edge: one valid solid
  each, the volume within 2e-4 of the notch turned 0.3 rad away.
- OCCT lab case `3757-thin-torus-rim-beside-a-notch`: those three, and the
  same with the notch 1e-5 and 2e-5 clear of the seam (failing, as traced
  above). The before/after proof is in
  [opencascade-patch-tests.md](opencascade-patch-tests.md#3757).
- `cli.chamfer_thin_torus_rims_and_notch_beside_the_seam`: the stress
  corpus' S2546 with MitCad's commands, ok, the lab's volume (1217.02002)
  within 1e-5. The rounded items (S1100, S6242, S7982) are the tori beside
  the seam, which still fail: no MitCad test for them.
