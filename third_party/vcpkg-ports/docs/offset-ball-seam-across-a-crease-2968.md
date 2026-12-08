<!-- SPDX-License-Identifier: MIT -->
# A ball's seam across a crease: the branch found again is added only where it is new (2968)

mitcad#2968 (the acid tests' acid-9 stage 5, a shell of a twisted tower).
Back to the [port's README](../README.md).

## Overview

- **2968** keeps the offset's intersection of two faces from coming in two
  overlapping pieces where the faces meet along two edges split at a
  sphere's seam.
- The design: a ruled loft from a 40 x 40 square at z 0 to the same square
  turned 45 degrees at z 100 (four twisted faces), bored, cut by a ball of
  radius 55 centred at (0, 0, 50), its edges with the ball rounded 1, then
  Shell 1 with the top removed. MitCad's cavity route offsets the body 1
  inside; that offset was not done even with the bore and the roundings
  left out.

## The case

The ball's seam (its meridian on +x) crosses the ball's patch at the top
corner on +x, and with it the edge between that patch and one of the
twisted faces: the crease is two edges, split at the seam's vertex. The
offset (`BRepOffset_MakeOffset`, sharp joins) intersects the offsets of the
two faces with the first edge (`BRepOffset_Inter3d::ConnexIntByInt`,
`BRepOffset_Tool::Inter3D`), and with the ball's patch closed in u, Inter3D
keeps the piece of the branch nearest to that edge alone: the branch is
split at the seam, and the edge (from the seam's vertex to the corner)
lies wholly beside the piece past the seam. Intersected again with the
second edge (patch 2542: the pair's other edges get their own branches),
the branch came in one piece, from the top across the seam to the far end
of the enlarged faces, which ran on along the piece the pair had already.
Both were kept, overlapping; neither was cut at the corner where the other
twisted face's offset meets them, and neither offset face got a loop
(`BRepOffset_MakeLoops`: the ball's offset of four edges and the twisted
face's of ten made no face). The ball turned so that its seam crosses no
edge (20 degrees), or crosses the other twisted face's edge (-10), builds.

## 2968-brepoffset-branch-past-a-seam-added-only-where-new

In `ConnexIntByInt`, where a pair intersected before is intersected again
with another of its edges, a new piece that is not along the pieces the
pair has (`AlongAPiece`) is cut at the vertices of those pieces that lie
inside it (`PartsNotAlongPieces`), each part ending at that vertex, and
only the parts whose middle lies on none of those pieces are added. Where
no part runs along them, the piece is added whole, as before. Here the
piece is cut at the vertex where the first piece starts (on the seam), and
only the part from the top to the seam is added: the two edges of the
crease get one piece each, as the nearest-piece choice of patch 2140 then
gives them.

## Proof

In the OCCT lab (case 2968-ruled-loft-in-a-ball-seam-across-a-crease): the
loft cut by the ball, faces on one surface merged, offset 1 inside, sharp
joins, the ball's seam at 0, 10, 20 and -10 degrees. Without the patch 0
and 10 are not done, 20 and -10 build; with it all four build one valid
shell of 14 faces of the same volume (126561.0 mm3). The port test
geometry.port.2968
([opencascade-patch-tests.md](opencascade-patch-tests.md#2968)).

## What it does not do

acid-9 stage 5 still stops in MitCad after this patch; the next causes,
found in the lab on the same body:

- the ball's patch split at its seam into two faces (as the boolean leaves
  it before the faces are merged): the twisted face meets two faces on the
  same sphere, two pairs give the same branch, and the offset is not done
  (merged into one face, it builds, also with the top face moved out by a
  quarter of the wall as the cavity moves a removed face);
- the body the cavity route makes by taking the roundings away (their
  neighbours extended): its offset is not done;
- the bore, which passes 0.007 from the twisted faces: its offset crosses
  theirs away from any common edge, which the offset does not resolve.

## The roundings taken away (defeaturing)

The same design's next step: with the bore filled, MitCad's cavity takes
away the sixteen 1 mm roundings (no wider than the 1 mm wall) before its
offset, all at once (`BRepAlgoAPI_Defeaturing`). Each twisted face is
beside four roundings.

- **Before:** the gaps were filled feature by feature, each from an
  extension of the twisted face of its own (`BRepLib::ExtendFace` makes a
  new B-spline surface each time). The rebuilt solid kept the face's own
  region and each gap's piece on different surfaces, which the merge keeps
  apart, and the face's straight and round boundaries stayed split where
  the gaps were: 29 faces instead of 14. Its offset 1 inside was not done.
  Taking the roundings away one corner at a time gave 14 faces but left an
  edge with a tolerance of 0.397 mm, and that offset was faulty.
- **The patch (`BOPAlgo_RemoveFeatures`):**
  - a face beside several features on a surface other than an elementary
    one is extended once, by the longest extension any of its features asks
    for, and every feature fills its gap from a copy of that face;
  - before the merge (`JoinPieces`), the pieces on that extension that lie
    within the face's own surface are put back on it (the extension keeps
    the surface's parameters, so the pieces' curves on the surface stay as
    they are); a face on a trimmed surface whose basis surface a piece lies
    on, and a face beside another on the same sphere or cylinder held by a
    copy with the same parameters, likewise; an edge of the input between
    two pieces of one face of the input, which the merge would keep, becomes
    a copy of its own (the input's edges are not touched);
  - after the merge (`MergeStraightChains`), a chain of edges between the
    same two faces, met at vertices no other edge has and all on one line
    or one circle, becomes one edge on it with its curves on both faces.
- **After:** the tower without its roundings has the 14 faces and the edges
  of the tower built without them, its volume, and an offset 1 inside with
  the volume of the plain tower's offset (126 561 mm3 closed, 128 183 mm3
  with the top moved out 0.25). On the body MitCad builds, the shell of
  acid-9 stage 5 comes out of it: one valid solid.
