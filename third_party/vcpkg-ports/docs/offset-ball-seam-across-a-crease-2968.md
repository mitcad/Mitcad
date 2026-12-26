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
    for, and every feature fills its gap from a copy of that face (since
    patch 6436 from the part of it the feature asks for, on the same
    surface, and from the whole where that closes no gap);
  - before the merge (`JoinPieces`), the pieces on that extension that lie
    within the face's own surface are put back on it (since patch 6436 only
    where no piece lies beyond it; the extension keeps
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

## 4164-brepoffset-section-run-kept-past-a-seam-the-edge-does-not-cross

Patch 4164 (mitcad#2968, mitcad#4164): the same tower with the ball's seam
turned 20 or 25 degrees about z, clear of every edge, offset 1 inside with
the top face moved out 0.25 (as Shell's cavity moves the removed top).

- **Before:** `BRepOffset_Tool::Inter3D` got the section of a twisted
  face's offset and the offset of the ball's patch at the top corner beside
  it in two pieces, split at the ball's seam, and kept only the piece along
  the edge, up to the seam: patch 2415 keeps the run of pieces only where
  that piece does not reach past both ends of the edge, and here it does.
  With the top moved out, the corner of the top with those two faces moves
  along their section, past the seam (at 20 degrees the piece ended at
  (19.66, 7.16, 99.78), the top's offset is at z 100.25): neither offset
  face got a loop, and the offset was not done.
- **The patch:** the run is kept too where the piece ends at the seam of an
  offset face's periodic surface within four offset distances of the foot
  of a vertex of the edge on the piece (`SeamEndNearAVertex`), and the edge
  has no vertex on a seam of its own faces (`EndsOnASeam`: the ends of the
  edge's curve on the face at the bounds of the period of the face's
  surface, a trimmed surface's basis surface's). On the tower the seam end
  lies 2.2 mm past the foot, the offset 1.3 mm from it.
- **Left alone, as before:** where the edge was split at the seam (a patch
  the seam crosses), the piece ends where the edge's offset does; keeping
  the run there gave an invalid offset of 15 faces at 40 degrees. And where
  the seam lies further past the edge's ends: a plane cutting a cone's
  offset across the cone's seam (the lab's cases 2383-cone-notch-on-ring-top,
  2631-drafted-boss-ribs-wall-out and 2800-boss-wall-in-rib-past-the-seam,
  the seam 13 or more offset distances away), where keeping the run made
  the offset invalid or run past the lab's time limit.
- **After:** at 20 and 25 degrees the offset is valid, 14 faces, 128 183
  mm3, as at 0 degrees. MitCad's own sphere has its seam along x (0
  degrees), which builds.

### The seam near a corner of a patch (mitcad#4164)

The same patch, extended for the turns 15, 30, 60 and -30 degrees. There
the seam passes near a corner of a ball patch: at 15 the top patch's
corner with a twisted face and the top (the patch spans about -15.8 to
15.8 degrees at z 100), at 30, 60 and -30 a bottom patch's corner with a
twisted face and the bottom (29.2 to 60.8 degrees at z 0). The edge
between the patch and the twisted face is split at the seam into a long
edge and a short one (0.37 mm at 30 degrees), from the seam's vertex to
the corner.

- **Before:**
  - The pair's section was kept for the long edge, and the short edge got
    a copy of it (the copy rule of patch 2418 in
    `BRepOffset_Inter3d::ConnexIntByInt`: an edge whose own points lie
    nearest a piece it does not own gets a copy). `BRepOffset_Inter2d`
    met the two copies at the foot of the seam's vertex (patch 2542,
    `MeetOnOneCurve`). But the short edge's offset vanishes: the corner
    of the three offsets lies behind that foot (at 30 degrees the foot at
    z 0.706, the corner with the bottom's offset at z 1). The two images
    overlapped between the foot and the corner, and the twisted face's
    offset got no loop: 30 not done, 60 and -30 invalid (126 729 mm3), 15
    closed invalid (126 784 mm3).
  - At 15 with the top moved out 0.25, the corner of the top's offset
    with the twisted face's and the patch's moves along their section
    past the seam, to about 29 degrees: the short edge's image is the
    section's piece past the seam. `Inter3D` kept the run of pieces only
    for an edge with no vertex on a seam, and the pair's second
    intersection dropped the run anyway, as running along the piece the
    pair had: not done.
- **The patch, three parts:**
  - `BRepOffset_Tool::Inter3D`: for an edge split at the seam, the run is
    kept too where the edge runs from its seam vertex away from the
    piece chosen (`LeavesPieceAtSeam`), and the piece's seam end lies
    within four offset distances of the foot of that seam vertex
    (`SeamEndNearAVertex`, that vertex alone: the piece ends at the seam
    where the vertex's offset lies).
  - `ConnexIntByInt`, the pair intersected again: a new piece that runs
    along the pieces the pair has adds its parts past them
    (`PartsNotAlongPieces`): the piece past the seam.
  - `ConnexIntByInt`, the copy rule: where the edge and the edge owning
    the piece are the two edges of a crease split at a vertex with only
    the pair's faces around it, the edge's corner is found where one of
    its pieces crosses the offset of the face beyond its other vertex
    (`CreaseEdgeOnPiece`). If the corner lies on the shared piece behind
    the seam vertex's foot, the edge's offset vanishes: the piece stays
    shared, the edge gets nothing of its own, and `Inter2d` takes the two
    edges with one image once, from corner to corner. If the corner lies
    on another of its pieces (past the seam), the piece is the other
    edge's alone and this edge gets no copy of it. Otherwise the copy
    rule applies as before.
- **Left alone, as before:** a section that crosses the offset's seam far
  from the seam vertex's foot. In the lab's case
  2800-boss-wall-in-rib-past-the-seam (rib352-in) the rib's side is split
  at the cone's seam at z 2.58, while the section with the shrunk cone
  reaches the shrunk cone's seam at z 9.21. A first version measured from
  the corner and kept the run there: the offset came out as the plate
  alone (3200 mm3, the boss and the rib lost) instead of not done.
- **After:** every turn of 0, 10, 15, 20, 25, 30, 35, 40, 45, 60, -10 and
  -30 degrees is valid, 14 faces, 126 561.0 mm3 closed and 128 183.0 mm3
  with the top moved out, both as at 0 degrees.
