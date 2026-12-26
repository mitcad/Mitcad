<!-- SPDX-License-Identifier: MIT -->
# The sharp wall of a notched cup (6287)

mitcad#6287. Back to the [port's README](../README.md).

## Overview

- **6287** builds the wall with sharp joins of a cup with a notch through
  its side, 2 mm inside, with the top, the notch's round, the pocket's floor
  or the bottom removed, or closed. Patch
  [5467](opencascade-patch-tests.md#5467) ended those offsets within a
  second instead of 13 to 20, but not done.
- It also builds the wall where a removed face is met smoothly along some of
  its edges and at an angle along the others, on any body.

## The case

A cup (a cylinder of radius 65.86 and height 109 with a round pocket) with a
notch through its side: two walls that are arcs of radius 306 and 452 and a
round of radius 5.9 between them, tangent to both. The offsets of the notch's
faces and of the cup's sides are enlarged and intersected whole. Their
sections are cut where they cross the seam of one of the surfaces, so the
image of one edge is a chain of pieces, of which one or two bound the wall.

## 6287: the corners on a section in pieces

### 6287-brepoffset-sharp-wall-of-a-notched-cup-built

**The piece at a corner.** `BRepOffset_Inter2d::ConnexIntByInt` intersects
the images of two edges at their corner by the piece at each chain's end.
Patch 5467 takes a piece between the ends where that lies nearer. Two corners
of the cup need more:

- The left wall's surface has its seam on the far side of the cup. Its
  section with the cup's side is two pieces, one on the near side with both
  corners on it, one on the far side. For the lower corner the far piece was
  taken, and the smooth edge's offset met it on the far side of the cup. The
  nearest piece is now taken at the chain's other end too. Where the pieces
  close on themselves (the pockets' rings of the lab case
  4470-ball-retainer-synthetic) the end piece stays.
- The round's section ends in a piece 0.7 long past the round's seam. The
  smooth edge's offset meets the piece before it. Both pass about as near to
  the corner, so the distance does not tell them apart: the piece that the
  smooth edge's offset meets is taken (`PieceMetBySmoothEdge`).

The 2D intersection that seemed to miss the crossing at the very end of the
round's tangent line, as patch 5467's notes had it, was the consequence of the
second: with the corner found on the right piece nothing is left for it to
find, and it is unchanged.

**The trimming.** `TrimEdge` keeps the outermost vertices of a piece, and
`AddJointsOfPieces` adds the joints with the pieces beside it as vertices. A
piece with both corners on it was so kept from joint to joint, and the corners
between were lost. A joint now counts only where a neighbour meets the chain
past it, if the piece has two ends without it.

**Only with an offset of the whole body.** Offset Face moves faces with an
offset of their own while the body's offset is 0. The rules above judge by the
offset ("nearer by four offsets"), which is no distance there. The first form
of the patch applied them all the same, and an offset of 6 mm that folds a
wavy wall over itself (its tightest bend is 5.85 mm in radius) came out as a
body the checker takes for valid, where it is refused
(geometry.offset_face_wavy_band). With an offset of 0 the three rules are off
and everything goes as before the patch.

## 6287: a removed face met smoothly along some of its edges

The notch's round removed alone is tangent to the notch's two walls and at an
angle to the cup's two sides. The sides' offsets meet it. The walls' offsets
run 2 mm under it and never do, so the sides' offsets had no edge between
the walls' offsets and the removed face. The same holds for the top of a box
with two opposite edges rounded, and for the front of a block with one
upright edge rounded.

Patch 2462 ends the wall square to such a face along its edges, where every
edge is smooth, and patch 4166 has strips along its normal that end the
offsets as removed faces do. Here the face stays a removed face for its
neighbours at an angle, and the strips stand along its smooth edges alone:

- `FindMixedCap` finds such a face, the corners where a smooth edge meets
  one at an angle, and the faces whose offsets cross the strips there.
- `MakeMixedCapStrips` sweeps the smooth edges along the inward normal.
- `MakeMixedCapCorners` makes the vertex where the wall's end passes from the
  removed face to the strip: where the removed face's section with the offset
  of the face at an angle meets the smooth edge.
- `TrimSectionsOnTangentCaps` ends the strips' sections there. The smooth
  edge is cut in three: the removed face keeps the pieces at the corners, the
  strip the one between.

It applies to sharp joins, inside. Where the normal turns along a smooth edge,
where a neighbour's offset vanishes, or where the offset of another face
crosses the removed one, the offset goes as before.

A smooth edge on the seam of the removed face's own surface (a groove cut with
one cylinder, its round split in two along the lowest line, one half removed)
was left out as the removed face's seam and got no strip, so the offset was
not done. Patch [6343](opencascade-patch-tests.md#6343) takes for a removed
face's seam only an edge the face holds twice.

## Reports and tests

- Port tests: `geometry/tests/port/p5467-corner-on-a-piece-between-the-chains-ends.cpp`
  (geometry.port.5467), the cup's five walls, and
  `geometry/tests/port/p6287-removed-face-smooth-along-some-edges.cpp`
  (geometry.port.6287), a box and a grooved block; the lab's cases
  6287-notched-cup-sharp-wall-built and 6287-removed-face-smooth-along-two-edges.
  See [opencascade-patch-tests.md](opencascade-patch-tests.md#6287).
- The front of a block 60 x 40 x 20 removed beside a rounding of 5 mm that
  stays, 1 mm inside: geometry.suite.shell_vanishing (OCCT alone) and
  geometry.suite.faceops (MitCad's Shell without Tangent Chain) expected a
  refusal before and now the wall of 7310.504411 mm3.
- MitCad's Shell on the reporter's body:
  geometry.shell_cylinder_tangent_cut.reported and
  cli.shell_notched_cup_reported.
