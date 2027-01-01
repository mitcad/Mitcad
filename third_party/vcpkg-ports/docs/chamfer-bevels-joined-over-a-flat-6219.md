<!-- SPDX-License-Identifier: MIT -->
# A shaft's end bevelled deeper than the flat in it (6219)

mitcad#6219, follow-up of mitcad#6209. Back to the
[port's README](../README.md).

## Overview

- **6219** joins the bevels of two edge chains on one side face over a notch
  between them that is shallower than the bevel: one cone goes on across the
  notch. Before, only the two ends of one chain (3470) and two chains on two
  faces of one surface (0241) were joined.

## The case

A shaft of radius 15 whose end has a keyway 10 wide and 5 deep and a flat
1.5 deep. The arcs of the end's rim between them, 58.8 and 11.7 long, are two
chains, chamfered with 2. On the end the bevel reaches radius 13 and the flat
lies at 13.5, so the bevel takes the flat's end edge away and ends on the
flat in a curve, 0.5 from the end at its nearest. "compute of chamfer failed"
for every size tried from the flat's depth on; a bevel of 1, which ends on
the flat's end edge, was built.

## 6219-chfi3d-bevels-of-two-stripes-joined-over-a-flat-in-one-side-face

Two points where the build left the exact geometry, in order:

1. **The join was refused.** `ChFi3d_JoinAcrossNotches` took two stripes only
   where the notch parts the notched side into two faces of one surface. The
   flat and the keyway cut the shaft's side along a part of its length only,
   so the side stays one face; each bevel ended at the flat by itself. Two
   stripes on one notched face are now joined as well, where the edges
   their contacts end on and the chamfered edges are convex, that is where
   the notch cuts into the face. Without that condition two blends were also
   joined past what stands on the face between them, a bead on a wall
   (mitcad#4475) or ribs on a plate at a wall's foot (mitcad#4672), and three
   of the lab's cases became invalid or failed. (Since W-289, port patch 8289,
   two blends are joined over a rib lower than they are, but for a stripe
   dropped because its blend lies on the other's, as at that wall's foot.)
2. **The contact was cut back a turn too far.** Before the join, each end's
   contact on the common face is cut back to the end's section
   (`cutToSection`). The shorter chain's contact runs on over the flat and
   round to the keyway, more than half a turn past its section, and the
   section's parameter was taken in the period round that far end: 7.063
   instead of 0.780. The solid was invalid (59185.47 instead of 53491.93). A
   section inside the contact's own range is now taken there.

A bevel exactly as deep as the flat touches the flat's end edge in one point,
and the bevel's face would be pinched there. The two ends are not joined
then, and the chamfer fails as before.

### Results

DRAW's `chamf`, `mitcadchamf` and `mitcadchamfsel`; each result is one valid
solid. The exact volume is the body's common with the bevel's cone.

| shaft | bevel | before | after | exact |
|---|---|---|---|---|
| the flat 1.5 deep | 1 | 53597.92656 | 53597.92656 | 53597.92656 |
| | 1.5 | fails | fails | 53554.00495 |
| | 1.7 | fails | 53531.36930 | 53531.36930 |
| | 2 | fails | 53491.93305 | 53491.93305 |
| | 3 | fails | 53315.01804 | 53315.01804 |
| its side's seam at four other places | 2 | fails | 53491.93305 | 53491.93305 |
| the flat 3 deep | 3.5 | fails | 51834.45766 | 51834.45766 |
| 780 long, a round keyway end, a centre hole, both ends bevelled | 2 | fails | 544917.55431 | 544917.55429 |

## Reports and tests

The port test geometry.port.6219, the lab case
6219-shaft-end-bevel-deeper-than-its-flat, and in MitCad
geometry.chamfer_rim_over_flat and cli.ipt_shaft_end_1_reported
([opencascade-patch-tests.md](opencascade-patch-tests.md#6219)).
