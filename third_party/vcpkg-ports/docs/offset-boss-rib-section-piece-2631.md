<!-- SPDX-License-Identifier: MIT -->
# A rib's side cut by a drafted boss's offset on the far side of the axis (2631)

mitcad#2631, GitHub mitcad/Mitcad#767. Follow-up of
[2415](offset-seam-and-intersection-chain-2415.md), which keeps a chain of
pieces where the intersection along an edge of a closed face comes in
several. Back to the [port's README](../README.md).

## Overview

- **2631** keeps, of the pieces of a face pair's intersection, the one
  nearest to the edge where it is less than half as far from the edge's
  middle as the piece the angle rule picks.
- The reported design: a shelled box with a Boss on its floor, the boss
  drafted 2 degrees with three ribs 7 mm high (their tops 3 mm below the
  boss's top), two up to the box's walls, and a hole drafted 1 degree.
  Offset Face (and Press Pull) moved the boss's wall in, but 0.6 mm out it
  said that the body rebuilt around the faces does not close up.

## The case

MitCad's Offset Face moves whole faces by the kernel's offset of the body
(`BRepOffset_MakeOffset`, Skin, the intersection join, the moved faces
their own offset, every other face 0). A rib's side is a plane parallel to
the boss's axis; the offset of the boss's cone cuts it in one curve that
runs round the axis on both sides (the two halves of a hyperbola, joined
near the apex). `BRepOffset_Tool::Inter3D` intersects the enlarged faces;
where the plane crosses the half-plane of the cone's seam, the section
comes in two pieces split there, one on each side of the axis, each running
from the apex to the far end of the enlarged cone. Where a face of the pair
is periodic, Inter3D keeps one piece: the one whose middle lies in the
direction of its point nearest to the edge's middle (the smallest angle
between the two). Both middles lie some 10^6 mm away, nearly in the same
direction, and the piece on the far side of the axis won by a fraction of a
degree.

The rib's side and top were then trimmed where that far piece meets the
rib's top, 5.3 mm across the boss (a boss of radius 3, a rib at 90 degrees
to its seam), the rib's top got that vertex as well as its own arc, and the
shell did not close: by the rib's angle the offset gave no shape, an
invalid one or a closed shell of a part of the faces (a plate's boss and
rib alone, 267.2 mm3; the reported shape without its box's cavity). The
same wall moved inward came out right. A cylinder (no draft) cuts the side
in two separate lines and worked too; so did a draft of 0.5 degrees (its
apex 344 mm up), not measured further.

## 2631: the piece nearest to the edge

### 2631-brepoffset-intersection-piece-nearest-to-its-edge-kept

- `BRepOffset_Tool::Inter3D`, in its removal of excess edges where a face
  of the pair is closed: besides the piece with the smallest angle, the
  piece nearest to RefEdge's middle is found (the same projection gives
  both). Where it is less than half as far as the angle's piece, it is
  kept instead: the edge's image lies near the edge, within the offset's
  reach, and a piece on the other side of a boss is not. Where the angle's
  piece is the nearest, or about as near, nothing changes; the chain of
  pieces of 2415 grows from the piece kept as before.

## The cases

The OCCT lab's case `2631-drafted-boss-ribs-wall-out`: a boss drafted 2
degrees (radius 3 at its foot, 10 high, seam at +x) on a plate with a rib
0.9 thick and 7 high, its sides drafted 1 degree, at an angle about the
axis; the boss's wall moved 0.6 out and 0.6 in. Expected: the volume of the
same body built with the boss's cone grown (or shrunk) 0.6 along its
normal.

| Body | Expected (out / in) | Before, out | After, out | In, before and after |
|---|---|---|---|---|
| rib at 0, 90, 141, 261 degrees | 3582.43 / 3375.83 | none, 267.20, invalid, none | 3582.43, valid | 3375.83, valid |
| rib at 21 degrees | 3582.43 / 3375.83 | invalid (0 mm3) | 3582.43, valid | 3375.83, valid |
| rib at 90 degrees, upright sides | 3584.96 / 3379.40 | none | 3584.96, valid | 3379.40, valid |
| the boss drafted 10 degrees | (not built) | none | 3460.89, valid | 3306.44, valid |
| shelled box, three ribs and a hole (the report's shape) | 13501.40 / 13307.90 | 43814.00 (no cavity) | 13501.40, valid | 13307.90, valid |

A rib at 10 degrees moved in gives an invalid shape with and without the
patch (3386.47 mm3); that is another fault of the inward offset, not this
one: the short edge of the boss's foot between the seam and the rib's side
turns over, fixed by
[patch 2800](offset-crease-turned-over-at-a-seam-2800.md).

## Reports and tests

- The port test, the lab case and the cli test on the reported design:
  [opencascade-patch-tests.md, section 2631](opencascade-patch-tests.md#2631).
- Report for OCCT: the plate with the drafted boss and one rib at 90
  degrees (OCCT alone, the lab case's `rib90`) is the reproduction.
