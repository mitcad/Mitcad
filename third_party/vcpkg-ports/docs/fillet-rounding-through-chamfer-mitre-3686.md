<!-- SPDX-License-Identifier: MIT -->
# A rounding through a chamfer's mitre (3686)

mitcad#3686, six designs of the `.sldprt` import (a follow-up of
mitcad#2930). Back to the [port's README](../README.md).

## Overview

A square block on a plate whose outline at its end is chamfered (0.5 at 45
degrees), its four upright edges then rounded with 15. Each rounding's edge
ends at a vertex of four edges: the two side faces end there at the two
chamfer planes, which meet in the mitre. The bodies stored in the file
carry the chamfer round each rounding: past the section through the
vertex the cylinder of 15 goes on as a cone of 45 degrees on its axis,
tangent to both chamfer planes, 14.5 across at the end face; the mitre is
gone. The body is the one the edges give when they are rounded first and
the outline chamfered after. (In those files a later chamfer of 0.5 on
the rounding's arc at the end face makes that cone; see *In the .sldprt
import* below.)

OCCT took the end as one with more than three edges at the vertex
(`PerformIntersectionAtEnd`): it cut the rounding by the faces at the end
and filled the corner with a surface whose boundary crossed itself
(`BRepCheck_SelfIntersectingWire` on the fillings and the end face). The
import's replay of those designs stopped at that rounding and took the
stored bodies from there.

## 3686: the rounding runs on through the mitre as a cone

### 3686-chfi3d-rounding-through-a-chamfer-mitre

- `ChFi3d_Builder::PerformRoundingThroughMitre`, tried first where a lone
  stripe ends at a vertex of more than three edges
  (`PerformFilletOnVertex`). It takes the end where the stripe is a
  cylinder of its constant radius between two planes, the vertex has four
  edges (the spine's edge, each face's edge to its chamfer plane, the
  mitre), both faces' edges at the vertex are lines square to the spine,
  the chamfer planes are as steep to the axis as each other (within 1e-6
  radians), and the mitre's other end is a vertex of three edges whose
  other face is a plane square to the spine. The cylinder's contacts at the
  section through the vertex, and their lines in the chamfer planes to the
  end plane, must lie inside those faces' edges.
- The stripe ends at that section (its last piece's points on the two
  faces' edges, the section's arc its end curve, the spine's end free). A
  corner stripe follows: one piece on the cone about the cylinder's axis
  through the section's circle, tangent to both chamfer planes along their
  lines from the contacts, from the section to its circle in the end
  plane; its frame is chosen so that its normal goes the blend's way at the
  contact. The end plane holds the circle as a curve whose kept side is
  the one away from the mitre's far vertex, read in the plane's own
  parameters whichever way the plane lies in the solid (an end face at
  either end of the spine); the chamfer planes keep the side of the cone's
  lines away from the vertex; each edge cut keeps its part away from the
  vertex near it. The mitre, both its vertices and the edges' parts towards
  them go.
- Everything else at such vertices is unchanged: any other end (planes not
  square, the chamfers unequal, more faces at the mitre's far end, a
  blend that is not a cylinder) goes to `PerformRolledPastEnd` and
  `PerformIntersectionAtEnd` as before.

## In the .sldprt import

In the six reported designs of the corpus (three parts, each in two
folders) the rounding of the block's upright edges now replays as a
parametric feature, valid. The next item, a chamfer of 0.5 on the four
arcs where the roundings meet the end face, then finds no edge: the arc
it names is a quarter circle of 15 running from contact to contact on the
end face, so in the file the rounding ran on through the chamfer to the
end face at its full radius (the chamfer planes cut back at the rounding's
contacts, small steps left there), and that chamfer made the cone. The
designs' final shape is the one this patch builds in the rounding; their
replay still takes the stored bodies from that chamfer on (mitcad#3686,
open: either the rounding reproduces the file's intermediate shape, or
the import takes such a chamfer as already made).

## Reports and tests

- Port test `geometry/tests/port/p3686-rounding-through-chamfer-mitre.cpp`
  (ctest `geometry.port.3686`), OCCT alone: a block 67.58 x 67.58 x 20.5
  built as a box (its upright edges running up) and as a square pulled down
  from its top (running down), its outline chamfered with 0.5 or 2 at the
  top or the bottom, the upright edges rounded with 15: one valid solid of
  18 faces, four cones of 45 degrees 15 - d across at the end face, no
  other kind of face, the volume the rounded block's less the chamfer's
  triangle swept along the rounded outline (Pappus round the arcs) within
  1e-7 relative. Before the patch every result was invalid.
- OCCT lab case `3686-rounding-through-chamfer-mitre`: the same blocks
  (box and pulled down, chamfered 0.5 at the top and the bottom and 2 at
  the top). Before the patch all invalid (14 faces); after it valid, 18
  faces, the volumes 89625.4 (0.5) and 89175.1 (2), equal to the same
  blocks rounded first and chamfered after. Of the lab's shared set (150
  cases) only 3638-offset-arc-join-volume also differs (its edge order and
  default-precision volume vary; same topology and precise volume). OCCT's
  blend and chamfer groups against the chain without the patch (754
  cases): nothing fixed, broken or changed.
- Report for OCCT: the box above with `BRepFilletAPI_MakeChamfer` on its
  top outline (0.5) and `BRepFilletAPI_MakeFillet` on its four upright
  edges (15): an invalid solid, its corners filled with self-intersecting
  patches.
