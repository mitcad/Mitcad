<!-- SPDX-License-Identifier: MIT -->
# The corner of two chamfers across tangent edges (3163)

mitcad#3163, follow-up of mitcad#3140 and of
[3038](chamfer-across-a-tangent-edge-3038.md). Back to the
[port's README](../README.md).

## Overview

- **3163** builds the corner where two chamfers across tangent edges meet
  (opt-in through `BRepFilletAPI_MakeChamfer::SetTangentEdges`, port
  patch 3038): the edges between a block's top and the roundings of its
  top loop, chamfered together.

## 3163-chfi3d-corner-of-two-chamfers-across-tangent-edges

### The case

A block of 60 by 40 by 25, its top's outer loop rounded 2, then the four
edges between the top and the roundings chamfered 4 across the top and 2
down the rounding; the same on a shim of 4 by 3 by 2 (0.15, chamfered 0.3
and 0.15) and on a plate of 1000 by 200 by 1 (0.2, chamfered 0.4 and 0.2).
One such edge alone built (3038); any two edges meeting at a corner of the
top failed ("compute of chamfer failed"; MitCad: "chamfer failed; the
distance may be too large for the edges").

### The cause

At a corner of the top, the two chamfers' contacts on the top cross inside
the top (4 from both edges), and the corner (`PerformTwoCornerbyInter`)
turns on the edge between the two roundings, the pivot: each chamfer's
contact on its rounding must reach it. That contact reaches the pivot only
past the corner's vertex (1.73 past it on the block: the chord of 2 on the
rounding lies 1.73 out from the edge, and the pivot is the mitre of the two
roundings), where the chamfer's contact on the top has already left the top
across the other chamfered edge.

OCCT walked neither chamfer past the vertex. `PerformExtremity` flags an
end whose faces are tangent at the vertex as one where the bevel vanishes
(`TangencyExtremity`: as a rounding running out where its faces turn
tangent), and such an end is neither extended nor walked past; across a
tangent edge the faces are tangent all along, and the bevel keeps its
width to the vertex. Each chamfer's contact on its rounding stopped short
of the pivot, not on any edge, and the corner failed. Without the flag
the walk ran on past the vertex but stopped where its contact on the top
crossed the other chamfered edge, and went on onto the rounding beyond
("PerformSurf Not Implemented": a chamfer cannot roll on an edge).

### The change

1. `ChFi3d_ChBuilder::ExtentTwoCorner` recognises the corner: two chamfer
   stripes (the builder taking tangent edges) meeting at a vertex, their
   edges' common face, each edge tangent between that face and its other
   face, and an edge through the vertex between the two other faces (the
   pivot). Their ends there are not ends where the bevel vanishes
   (`SetTangencyExtremity(false)`); both spines are extended past the
   vertex as two chamfers meeting on their common face are
   (`ExtentSpineOnCommonFace`), and the ends are recorded
   (`myTangentCornerStripes`, with the end and the common face).
2. `PerformSetOfSurfOnElSpine` walks such a stripe with its common face's
   surface unbounded (a face of that surface with no edges, as
   `WalkedBridgeOverGap` walks over a gap): past the vertex its contact
   there runs on outside the face, and the walk stops where the other
   contact reaches the pivot, an edge of its rounding. The pieces hold the
   common face itself. The corner then finds both chamfers' contacts on
   the pivot at one point and the crossing of their contacts on the top,
   and cuts both there.
3. Where the contact on the common face leaves the face anywhere but past
   such a corner (sampled against the face, `ChFi3d_ContactInFaceBetweenEnds`:
   a notch or hole of the face along the edge), or the unbounded walk fails,
   the stripe is walked again within the face, as before.

### Results

In the OCCT lab (case 3163-rounded-top-loop-chamfers): each chamfer of the
whole loop is one valid solid taking away the exact volume (each edge's
section between the bevel's chord, the top and the rounding's arc, along
the edge between the mitre planes of its corners): block 425.242288 (exact
425.242288), shim 0.166111 (0.166111), plate 56.649036 (56.649037); two
adjacent edges of the block, one valid solid; before, the two edges and the
loop failed. One edge alone is as before (88.763955). Of the lab's shared
set (103 cases) only that case differs; OCCT's blend and chamfer groups
(754 cases) are unchanged against the chain without the patch. The test:
[opencascade-patch-tests.md](opencascade-patch-tests.md#3163).

Two adjacent edges chamfered with different distances (4 and 2 beside 3
and 1.5, or 4 and 1.5) build as valid solids too (a DRAW exploration).
Not covered: a notch or hole of the common face across a chamfer's
contact on it (the stripe is walked within the face and the corner fails
as before).
