<!-- SPDX-License-Identifier: MIT -->
# Arc join: two faces met along several edges apart (4448)

mitcad#4448, follow-up of mitcad#4369. Back to the
[port's README](../README.md).

## Overview

- **4448** gives, in the arc join's offset, each edge between two faces its
  own piece of their moved surfaces' intersection where the faces meet
  along several edges apart, as patch 2542 does for the intersection join.
- The case: the Rounded shell of half a torus with a ball below its flat
  face, one of the stress corpus's commonest shell items (mitcad#4369), was
  invalid in the geometry kernel's offset.

## The case

Half a torus (centre circle 3000 across, tube 800, the part above z = 0)
with a ball 160 across centred on its flat face on the centre circle, half
of it hanging below the flat. The flat face meets the torus along two
circles, radius 1100 and 1900. Hollowed 48 inside with the Rounded shell
type (`BRepOffset_MakeOffset`, Skin, the arc join), the offset is the set
of points 48 or more inside: the tube's part above z = 48, the ball's own
cavity (radius 32) and, round the ball's foot, the rolling ball's room
(radius 80 - sqrt(48^2 - z^2) at height z about the ball's axis), four
faces.

`BRepOffset_Inter3d::ConnexIntByArc` intersects each pair of offset faces
once (`IsDone`), with the first edge between them as the reference, and
`BRepOffset_Tool::Inter3D` keeps only the pieces nearest to that edge. The
moved flat face and the moved torus got the piece of the outer circle only
(radius 1848.71); the inner one (radius 1151.29) was missing, the moved
torus ended at its old inner rim at z = 0, and the result was an
unorientable shell with a wire that does not close. The same 1000 times
smaller. The half torus alone fails the same way (its offset invalid, 1.904e9
mm3 instead of 1.517e9). The intersection join already handles such a pair
(`ConnexIntByInt`, patches 2542 and 2968).

## 4448: the pair intersected again for each edge, arc join

### 4448-brepoffset-arc-join-pair-met-along-edges-apart-gets-each-piece

- `BRepOffset_Inter3d::ConnexIntByArc`: where the pair of offset faces of
  an edge of the join's kind is already done, `StoreOwnPieces` (new)
  intersects it again with this edge and stores the pieces, or their parts,
  that do not run along a piece both faces have already (`AlongAPiece`,
  `PartsNotAlongPieces`, as `ConnexIntByInt` does since 2542 and 2968). A
  pair met along one edge, or along pieces of one curve split by seams, gets
  nothing new (the pieces run along the ones it has).
- A piece whose own ends and three inner points all lie on the pair's
  pieces (`RunsOnPieces`, new) is the piece the pair has, found again as
  this edge's nearest piece, and is left out. `AlongAPiece` projects the
  edge's ends and middle onto the piece and misses it where a point has no
  projection on it: a slotted loft's bottom and the slot's round end meet
  along the end's arc and along a line across the slot, and the line's
  nearest piece is the arc's. Without this check the arc-join cases of
  such bodies in the lab's shared set (2383, 2415, 2433, 2462, 2494, 2535,
  4316) came out invalid or not at all.

## Reports and tests

- Port test: `geometry/tests/port/p4448-arc-join-pair-met-along-edges-apart.cpp`
  (ctest geometry.port.4448), and the lab's case 4448-half-torus-arc-join;
  see [opencascade-patch-tests.md](opencascade-patch-tests.md#4448).
- MitCad: `geometry.shell_rounded_half_torus` (the Rounded closed shell of
  the half torus with the ball, rebuilt with MitCad's primitives and
  booleans: one valid solid with the exact cavity).

## The stress items after 4448 (mitcad#4487)

mitcad#4369's 63 stress items whose sharp shell failed at an unmet edge
(43) or corner (20), each run with its shell made Rounded, through the
stored releases' mitcad-cli: 0.87.0 without this patch, 0.89.0 with it
(and with the arc-join and shell changes merged between them). An item
counts when the shell gives the expected number of closed, valid solids.

| Items | Rounded builds, 0.87.0 | Rounded builds, 0.89.0 |
| --- | --- | --- |
| unmet edge | 33 / 43 | 43 / 43 |
| unmet corner | 5 / 20 | 13 / 20 |
| of them half a torus (cut flat, a ball or boss joined) | 1 / 18 | 18 / 18 |

- Every half-torus item builds Rounded in 0.89.0; in 0.87.0 they failed
  as an inside wall running through the body's faces, as no solid, as
  several solids or as offset faces that do not close up.
- The seven corner items left: six fail in both releases (a variable
  rounding's item gives an invalid face; three patterns along a path, of a
  ball, a cylinder and a spline body, cannot be joined into the inside of
  the wall; a flat item after a pattern and a cylinder before a rounding
  have offsets that do not close up). One, a boss tangent to a spline side within
  tolerance with a ball on the top, built in 0.87.0 and 0.88.0 (which holds
  this patch) and gives an invalid face in 0.89.0: mitcad#4918.
- In 0.89.0 the sharp shell itself builds 55 of the 63 items (all 43 edge
  items, 12 of the 20 corner items), so its refusal no longer offers
  Rounded on them: the count of refusals offering Rounded (mitcad#4320's
  measure, 13 / 43 and 4 / 20 on dev 904ffb05b2) no longer measures
  Rounded, and the table runs Rounded directly.
