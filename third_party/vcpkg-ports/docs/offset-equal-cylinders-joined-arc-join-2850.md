<!-- SPDX-License-Identifier: MIT -->
# Two equal pipes joined, Rounded: the offsets share their vertex where they touch (2850)

mitcad#2850, GitHub mitcad/Mitcad#829. Follow-up of
[2770](offset-equal-cylinders-joined-2770.md), which builds the same wall
Sharp. Back to the [port's README](../README.md).

## Overview

- **2850** gives the offset faces one vertex at a point where their offsets
  meet in one point (the faces round it with the same normal there and the
  same offset), with the arc join: a rounding tube along a crease edge that
  ends there closes in a degenerated edge.
- The reported design: two Pipe features of 25.4 mm along two lines of a
  sketch, the second ending on the first line and joined to the first pipe
  (the lines about 88 degrees apart). Shell with the three end faces open,
  Inside 2 mm, Rounded, failed (Sharp since 2770 is built).

## The case

The cylinders of two pipes of equal radius whose axes meet touch each other
at two points of their intersection, one radius above and below the point
where the axes meet ([2770](offset-equal-cylinders-joined-2770.md#the-case)).
The crease between them is four edges, each tangent at the end where it
meets one of those points. MitCad's Shell calls the kernel's thick solid
(`BRepOffsetAPI_MakeThickSolid`, Skin, the arc join, the three end caps
removed): with an inside offset each crease edge gets a tube of the wall's
radius between the offset faces' edges along it (`BuildOffsetByArc`,
`BRepOffset_Offset` of an edge).

The offset cylinders (radius 10.7) touch at the offsets of both points,
2 mm under them. Each offset face was made with vertices of its own there
(`MakeOffsetFaces` shares the offset vertex of a vertex only where every
edge at it is tangential, and the crease edges are not), so the two edges a
tube runs between ended at two vertices in one place, and the tube's end
there was an edge of no length with no curve, on no other face: four free
edges at the two points. The offset shell was not closed, the unwinding
(`SelectShells`) removed it, and the thick solid was not done.

## 2850: the offsets share the vertex where they meet in one point

### 2850-brepoffset-equal-cylinders-joined-arc-join

- `OffsetsMeetAtVertex` (`BRepOffset_MakeOffset.cxx`): at a vertex where
  every face round it has the same offset and, at the vertex, the same
  outward normal (sine within 1e-4), and an edge between two of them is not
  tangential, the offsets of those faces meet in one point.
- `MakeOffsetFaces`, with the arc join: after each face is offset, such a
  vertex of it takes the face's offset vertex in the map of shared shapes
  (`ShapeTgt`), as the vertices of tangential edges do, so that the faces
  offset after it take the same vertex. A tube along a crease edge ending
  there has its two edges ending at one vertex, and `BRepOffset_Offset`
  closes it in a degenerated edge (as at the end of a crease that ends in a
  point). With the intersection join nothing changes.
- The wall: the two offset cylinders, the four tubes (each from one of the
  points where the offsets touch to the seam's point of the crease, the
  tubes of an ellipse's two edges joined there) and the three ends; valid.

## The cases

The OCCT lab's case `2850-equal-pipes-joined-rounded`: the pipes of
`2770-equal-pipes-joined` (swept as MitCad sweeps them, and as OCCT's
primitive cylinders), the thick solid with the three end caps removed,
2 mm inside, Rounded. The volume by the adaptive integral (`vprops` with an
epsilon), and the least distance of the inside of the wall to the body.

| Body | Before | After |
|---|---|---|
| swept pipes, equal (the report's) | none | 25781.95, valid, 2 mm |
| swept pipes, the branch 25.146 mm | 25693.63, valid | the same |
| primitive cylinders, seams as MitCad's | none | 25781.95, valid, 2 mm |
| primitive cylinders, seams through the touching points | none | 25781.95, valid, 2 mm |
| primitive cylinders, the branch square to the first | none | 24249.0, valid, 2 mm |
| primitive cylinders, the branch 12.573 | 25693.6, valid | the same |

The Sharp walls of the same bodies (25804.90 equal, 25716.44 the smaller
branch by the adaptive integral) are the same with and without the patch;
the Rounded wall is smaller than the Sharp one by the inside corner along
the crease, rounded to the wall's thickness (22.95 mm3 for the equal pipes).

## Volumes in the lab

DRAW's `vprops` without an epsilon integrates each face with a fixed Gauss
rule. On the faces of the smaller branch's wall, bounded by the one closed
curve of the crease, that rule is 0.02 percent off: 25710.47 mm3 for the
Sharp wall (and 90401.9 for the body) against 25716.44 (and 90411.4) with
an epsilon of 1e-9, which is what MitCad's own volume (`volume_properties`,
`geometry/analysis`) measures. The equal pipes' faces, whose crease is cut
into four edges, give 25804.90 either way. The geometry is the same; the
lab's first number for mitcad#2770's control was the coarse rule's.
