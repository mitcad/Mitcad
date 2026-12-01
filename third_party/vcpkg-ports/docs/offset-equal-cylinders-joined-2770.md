<!-- SPDX-License-Identifier: MIT -->
# Two equal pipes joined: the crease's branch ends where the offsets touch again (2770)

mitcad#2770, GitHub mitcad/Mitcad#829. Follow-up of
[2462](offset-removed-face-met-tangentially-2462.md), which keeps only the
branch along a crease edge at an end where its faces are tangent, and of
[2542](offset-groove-ending-in-a-face-2542.md), which intersects a face
pair again for each further crease edge between them. Back to the
[port's README](../README.md).

## Overview

- **2770** ends the branch kept at a tangent end of a crease edge at
  another point where the offsets touch: the edges past it belong to the
  pair's other crease edges.
- The reported design: two Pipe features of 25.4 mm along two lines of a
  sketch, the second ending on the first line and joined to the first pipe
  (the lines about 88 degrees apart). Shell with the three end faces open,
  Inside 2 mm, Sharp, said that the offset faces do not close up; with the
  branch 25.146 mm the same Shell was built.

## The case

The cylinders of two pipes of equal radius whose axes meet touch each other
at two points of their intersection, one radius above and below the point
where the axes meet; their intersection is two ellipses crossing there.
The branch ends on the first pipe's axis, so its crease is two half
ellipses between the two points, concave between them and tangent at both;
the pipes' seams (in the plane of the axes, on the sides facing each other)
cut it into four edges, each tangent at one end. MitCad's Shell calls the
kernel's thick solid (`BRepOffsetAPI_MakeThickSolid`, Skin, the
intersection join, the three end caps removed). Its offset cylinders
(radius 10.7) touch at the offsets of both points, and the intersection of
the enlarged offsets is two whole ellipses crossing at both: seven edges,
all connected.

At the tangent end of each crease edge, `DropBranchesAtTangentEnd` (port
patch 2462) keeps the edge that leaves the point back along the crease
edge and the edges connected to it other than through that point. That
branch runs along its ellipse through the seam's point to the other point
where the offsets touch, and there took in the two edges of the other
ellipse that leave it: 4 of 7 edges kept for every crease edge, two of them
outside the wall. The offset faces got no loop, and the thick solid was not
done; MitCad's cavity (the fallback) could not be built either.

With the seams elsewhere (through the two touching points, or the branch
square to the first pipe) the crease edges end at the touching points in
other ways and the thick solid was built; with the branch smaller the
crease is one closed curve, concave all round, and the offsets do not
touch.

## 2770: the branch ends where the offsets touch again

### 2770-brepoffset-equal-cylinders-joined

- `DropBranchesAtTangentEnd` (`BRepOffset_Tool.cxx`), growing the kept
  branch from the edge at the tangent end: a vertex where three or more of
  the intersection's edges meet (two surfaces meeting at an angle meet along
  one curve through a point) and where the offset faces' normals are
  parallel (sine within 1e-4) is another point where the offsets touch; the
  branch is not continued through it. The edges past it are the branches of
  the pair's other crease edges, which `ConnexIntByInt` adds when it
  intersects the pair again with each of those edges (2542).
- Each crease edge now keeps 2 of the 7 edges (its own and the one along
  the next crease edge to the other point), and the wall is valid. Where
  the branch meets no such point, nothing changes.

## The cases

The OCCT lab's case `2770-equal-pipes-joined`: the reported pipes as MitCad
builds them (a circle swept along each line, fused, faces merged), and the
same with OCCT's primitive cylinders; the thick solid with the three end
caps removed, 2 mm inside. Expected: the volume of the body less the same
pipes 2 mm smaller in radius, fused.

| Body | Expected | Before | After |
|---|---|---|---|
| swept pipes, equal (the report's) | 25804.90 | none | 25804.90, valid |
| swept pipes, the branch 25.146 mm | (not computed) | 25710.47, valid | 25710.47, valid |
| primitive cylinders, seams as MitCad's | 25804.90 | none | 25804.90, valid |
| primitive cylinders, seams through the touching points | 25804.90 | 25804.90, valid | 25804.90, valid |
| primitive cylinders, the branch square to the first | 24271.90 | 24271.90, valid | 24271.90, valid |

The Rounded shell (the arc join) of the equal pipes is not built with or
without the patch; that is another fault, not this one, fixed by
[2850](offset-equal-cylinders-joined-arc-join-2850.md). The smaller branch's
25710.47 is DRAW's fixed Gauss rule; with an epsilon the same wall measures
25716.44, as MitCad does ([2850](offset-equal-cylinders-joined-arc-join-2850.md#volumes-in-the-lab)).
