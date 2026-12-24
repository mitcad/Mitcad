<!-- SPDX-License-Identifier: MIT -->
# A round notch across a rounded rim, thicker offsets than its roundings (6133)

mitcad#6133 (MitCad Cloud report #2361: Shell of a tray, 2 mm inside with
its bottom removed, its rim and a notch through it rounded 1.5 mm).
Back to the [port's README](../README.md).

## Overview

- **6133** keeps the offset of a round notch across a rim whose roundings
  vanish within the offset. Patch
  [0100](offset-projection-and-pipes.md#0100-brepoffset-faces-vanishing-within-the-offset)
  drops the vanishing roundings and intersects the offsets of the faces on
  both sides of them; at the notch it got one section where there are two,
  kept the balls' patches at the corners, and cut a shared section once for
  both sides of the notch.
- It also ends a face of no area: the offset of a strip narrower than its
  vertex's tolerance.

## The case

The tray (`geometry/tests/notched_tray.hpp`): 120 x 120 at the bottom, 50
high, its sides leaning 10 degrees; a pocket with leaning walls, its floor's
edge rounded 5; a cylinder of 5 along y in the plane of the rim's top
(z = 50) cut across the front. The notch's two edges with the top are
rounded 1.5, then the rim's outer and inner edges, whose roundings run down
into the notch and up again. 26 faces of radius 1.5: 22 strips and, at the
notch's four corners, balls' patches of three edges and a pole.

Moved 2 inside, all 26 vanish. The top's offset is the plane z = 48, the
notch's the cylinder of 7, and they meet along x = +-6.708. The wall under
the notch reaches down to z = 43.

What went wrong before, each found with the lab's traces:

1. The top and the notch meet across two strips, one at each side. The pair
   was intersected at the first, keeping the section nearest to it
   (x = -6.708), and the second got the same one. With only those two edges
   rounded the thick solid came out inside out (-153399 mm3, valid).
2. The balls' patches stayed: a row across one ends at a strip that vanishes
   between its two other sides, which patch 0100 took for a face that cannot
   be closed.
3. The rim's outer edge left and right of the notch lies on one line, and
   the section of the top's offset with the front's is one edge, given to
   both. Each edge's image is trimmed to its outermost ends, so the section
   ran on across the notch: the top's offset had a loop without the notch,
   and the notch's own offset, whose loop was right by then, was left out.
   Edges that two faces share get a copy for each connected part
   (`ConnexIntByInt`, "unique intersection"); the edges across vanishing
   faces did not.
4. Apart from the notch: the floor's rounding, a closed chain, ends in a
   strip 0.002 wide. The offset of its end edge has both ends in one vertex
   of tolerance 0.003. As a closed edge it made a wire, and a face, of its
   own in the offset of the pocket's wall. (Since patch
   [6156](fillet-closed-chain-ends-at-its-first-piece-6156.md) the rounding
   has no such strip, and the tray's walls have two faces less, the strip and
   its offset; bodies stored with one keep it.)
5. Where the notch's cylinder has its seam in the notch (along its lowest
   line, or beside it), the notch and the rim's roundings in it are two faces
   each. A side wall's offset then has two sections there, with the offsets
   of the two halves, following each other at the seam: arcs of one curve,
   each running on past the corner as far as its half's offset was enlarged.
   They have no crossing, and two tangential edges or more meet at the
   vertex, so patch 4423's rule took the end of an edge beside the other
   one as their corner: the far end of the one, 3.3 past the corner on the
   other's curve. The sections were trimmed there instead of at the offset
   of the seam, three offset faces got no loop, and the thick solid was not
   done with sharp joins. (With only the notch's edges rounded one
   tangential edge meets there, and the rule does not apply.)

## 6133-brepoffset-round-notch-in-a-rounded-rim-keeps-its-offset

- `BRepOffset_Inter3d::ConnexIntAcrossVanished`: a pair intersected before is
  intersected again at the further edge. Sections that lie on none the pair
  has are stored and are that edge's image; else the edge takes the pair's,
  as before. `ConnexIntByArcAcrossVanished` calls `StoreOwnPieces` (patch
  4448) there.
- `BRepOffset_Inter3d::SectionsApartAcrossVanished` (new), after it: the
  edges with one section are sorted into runs, two edges being of one run
  where they share a vertex or only edges of no image (those of vanishing
  faces that are across from none) lie between them; the first run keeps the
  section, each further one gets a copy. The chains of edges of patch
  [2535](offset-arc-join-wall-chain-2535.md) are one run each.
- `FindVanishingFaces`: a corner patch (`aIsCornerPatch`) vanishes: a face
  found vanishing, whose edges but poles are the ends of three vanishing
  strips, with one kept neighbour at most (then vanishing in both
  directions), the strips parting three kept faces in all. It gives no pair
  of its own.
- `BRepOffset_Inter2d.cxx`, `EndNearEdge` (patch 4423): an end is not taken
  as the corner where the edge ran along the other one from the corner to
  that end (`RunsAlongPast`, new); the corner is where each crosses the offset
  of the tangential edge between the two faces beyond.
- `BRepAlgo_Loop::Perform`: `JoinEdgesWithinVertex` (new) puts a wire of one
  closed edge lying wholly within its vertex's tolerance into the wire that
  passes through that vertex.

## Reports and tests

- Port test `geometry.port.6133` and the lab's cases
  6133-round-notch-in-a-rounded-rim and
  6133-round-notch-split-along-its-seam; see
  [opencascade-patch-tests.md](opencascade-patch-tests.md#6133).
- MitCad: `geometry.shell_notch_in_rounded_rim` (the tray, Sharp, Rounded
  and with a face's own thickness) and `cli.shell_notched_tray_reported`
  (the reporter's design).
- MitCad refuses a wall whose inside runs through a face of the body
  (`geometry/src/shell_cavity.cpp#wall_through_faces_error`) and tries its
  cavity instead, for bodies the kernel still builds so.
- Not this patch's case: the tray with its notch's edges sharp, arc joins
  (volume right, a wire that does not close), as before.
