<!-- SPDX-License-Identifier: MIT -->
# A concave rounding past a slight crease of its wall (2768)

mitcad#2768, GitHub mitcad/Mitcad#845. Follows
[0180](../README.md) (contours stopped where their edges turn) and 0980
(the ball turning about a slight concave crease). Back to the
[port's README](../README.md).

## Overview

- **2768** lets a concave rounding's contour run on at a turn where the
  face beyond a slight crease of its wall falls back away from the ball
  (no face there can end the rounding), and lets the ball of a concave
  rounding pass over a slight concave crease onto the face beyond.
- The reported design: a thin curved fin on a concave hub (a compressor
  fan's blade). Rounding the root of the fin's outer wall with 0.0625 in
  failed with "the fillet is wider than the face beside its edge and
  would take that face away, but cannot meet the faces beyond it". It
  failed at every radius; the rounding was never too wide.

## The case

The fin is a profile in the yz plane, 1.575 mm wide at its foot, extruded
97.79 mm along x and joined onto a hub revolved about z (a disc of 101.6
by 3.175 rising along a torus of 90.63 to a post of 12.7 at 76.2). The
fin's outer wall is an arc of 201.6 mm; at its top it meets the arc of
14.27 mm of the fin's tip at a concave crease of 1.76 degrees (the two
arcs are not tangent in the sketch). The crease is a line along x; where
it meets the torus, the wall's root edge turns by 2 degrees into the
tip's root edge.

MitCad rounds with the contours stopped at turns (0180): the contour of
the wall's root stops at that vertex, and the rounding has to end there,
cut by the face beyond the crease. That face is the tip's arc of 14.27,
which rises above the wall's surface only by 7 micrometres in a sliver
0.94 mm wide beside the crease and then comes back inside it: it does not
cross the rounding, at any radius. The corner failed ("IntersectionAtEnd :
Trying to intersect with NULL face" at 1.5875, "Failed to find face" at
0.3 and 0.02).

Without the stop (OCCT's own chain, the faces tangent within 0.1 rad) the
contour runs on along the tip's root, but the walk failed where the
wall's contact reaches the crease: 0980 takes a concave crease to a face
taken for tangent for one the ball turns about, rolling on its edge. That
is so for a convex rounding, whose ball lies inside the material, where a
concave crease turns away from it. The ball of this concave rounding lies
outside the material, the crease folds towards it, and the ball cannot
touch the edge.

## 2768-chfi3d-rounding-end-at-a-crease-of-its-wall

- `ChFi3d_Builder::PerformElement`: a concave rounding's contour does not
  stop at a turn where a face of its edge meets a face of the next edge
  across a crease taken for tangent and part of the face beyond lies
  inside the material beside the edge's face (under that face's surface,
  sampled over the face beyond). It runs on into the next edge, as
  without StopChainsAtTurns. Where the face beyond stays outside (a wall
  drafted outwards above a vertical one, mitcad#241), the contour stops
  and that face cuts the rounding as before; convex roundings are
  unchanged.
- `ChFi3d_Builder::StartSol`: the ball turns about a concave crease's edge
  (0980) only for a convex rounding; a concave rounding's contact passes
  onto the face beyond as onto a tangent one.
- DRAW: `mitcadblend result object rad1 ed1 ...`, a rounding of constant
  radius with the contours stopped at turns through the given edges and
  carried across notches, as MitCad builds it; it prints each contour's
  edges and, on a failure, the first faulty vertex, its corner kind and
  the computation's message.

The fin's root rounded with 1.5875 now runs over the crease along the
tip's root (one contour of 3 edges; the tip's root is split by the torus's
seam) to the tip's end face, which grows over the rounding's end, as the
fin's front face does at the other end: one valid solid of 14 faces, no
face under 0.001 mm², 37.562 mm³ added (0.3: 1.381, 3: 130.054, going
with the square of the radius).

## Known limit

Where the ball passes from the wall onto the tip's face, the two pieces of
the rounding are joined end to end and the gap between them is closed by
the edges' tolerance: 0.053 mm at 1.5875 (0.010 at 0.3, 0.102 at 3). The
ball touching the wall and the one touching the tip's face at the same
place along the root lie the radius times the crease's angle apart. Exact,
the wall's piece would end at the ball touching the wall, the tip's face
and the torus at once, and the tip's piece would start from it, with a
small piece of that ball's sphere (as wide as the gap at the wall)
between them.

## Reports and tests

- `geometry/tests/port/p2768-concave-rounding-past-a-crease-falling-back.cpp`
  (ctest geometry.port.2768): the fin on the hub rounded with 0.3, 1.5875
  and 3, and a wall on a floor whose side turns by 3 degrees, concave (the
  contour stops) and convex (it runs on).
- `tools/cli/fillet-exact-reported-test.cmake` (cli.fillet_exact_reported):
  the reported design (`github-845/` under MITCAD_MITCAD_REPORTED),
  previewed and added, at the volume of the same body rounded by OCCT
  alone.
- The OCCT lab's case `2768-fin-root-rounding`.
