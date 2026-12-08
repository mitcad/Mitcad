<!-- SPDX-License-Identifier: MIT -->
# A plate rounded at its top, then at its bottom, with half its thickness (3708)

mitcad#3708, a reported design (a wedge). Back to the
[port's README](../README.md). The same full round in one fillet is
[3578](fillet-full-round-closed-chains-3578.md); the ball standing still
at a corner is [1600](fillet-still-ball-corners-1600.md)'s.

## Overview

A 60 degree wedge of radius 120 whose three corners are rounded with 10,
extruded by 20. Its top outline is rounded with 10 in one fillet, then its
bottom outline with 10 in a second: the second rounding takes the side
faces (10 high below the first) away and meets the first at mid height, as
the full round in one fillet does. The outline's corners are arcs of the
rounding's radius, so the corners' roundings close to a point: quarter
balls whose centres are the core's corners.

The first rounding and the full round in one fillet built. The second of
two failed: the walk over each corner ("Path failed", the stripe's error
status 2), and MitCad went on to its ways round a failure (the reporter's
preview did not finish; in the kernel alone every one of these fillets,
the 0.1 % smaller one included, returns within 0.2 s). A box with
upright edges rounded with 10 (a rounded rectangle) failed the same way; a
stadium (half circles larger than the radius) and a plain box's edge did
not, as no ball stands still there.

## 3708: the ball standing still on the corner face's top edge

### 3708-chfi3d-plate-rounded-top-then-bottom-at-half-its-thickness-past-corners-of-that-radius

At each corner the straight piece before it (a plane's and the side's
analytic piece) ends with its contact on the side face at that face's top
vertex, where the corner face (a cylinder of the ball's radius about the
upright line through the ball's centre) begins. The ball stands still
there while its contact sweeps round the corner face, along the face's top
edge, where the first rounding's ball piece of the same sphere meets it;
its other contact is the bottom's point under the centre
(`ChFi3d_StandingBall`, `ChFi3d_StandingBallPiece`, mitcad#1427).

- `ChFi3d_StandingBall` took a sweep only where its middle lies inside the
  corner face. Along the face's top edge it lies ON the boundary: a sweep
  that runs along an edge of the face other than the one it starts from,
  within the ball's tolerance at seven points between its ends, is taken
  too.
- `ChFi3d_StandingBallPiece` set the ball piece's ends on that side on
  their arcs only (the corner face's upright edges). Here they lie at those
  edges' top vertices, as the straight pieces' ends do, and are now those
  vertices too. Without it the contact along the edge was moved onto the
  first rounding's ball piece (`ChFi3d_ContactsAlongFaceEdges`, 0014 and
  0140) with ends that were no vertices of it, and that piece came out as
  a face of no area: an invalid solid 12706 mm³ short.
- `ChFi3d_Builder::PerformSetOfKPart` (`StandingBallsInGap`): at the
  wedge's corners beside its outer arc the piece before the corner is the
  arc's torus, which starts no ball of its own; the ball piece is made
  backwards from the side's piece after the corner (EndBall), its start the
  section where the guide's normal plane passes the contacts' middle. That
  section lies at the gap's very start, where the search finds no change of
  sign, and the walk was left the whole corner. Where the piece before ends
  with the same ball at the sweep's far end, the ball piece now runs from
  there, as StartBall already runs up to the next piece where that starts
  with the same ball.

## Reports and tests

- Port test `geometry/tests/port/p3708-plate-rounded-top-then-bottom.cpp`
  (ctest `geometry.port.3708`), OCCT alone: the wedge, the wedge at 0.7
  (84, corners 7, 14 thick, rounded with 7) and the rounded rectangle
  150 x 90 x 20, their top outlines rounded, then their bottom outlines:
  one valid closed solid each, no side face left, the volume the full
  round's (the core's prism plus the half disc swept along the core's
  outline), the same as both outlines rounded in one fillet.
- MitCad's dressup: `geometry/tests/test_fillet_wedge_full_round.cpp`
  (ctest `geometry.fillet_wedge_full_round`): the wedge at both sizes, its
  top face rounded, then the bottom face of that result, and both faces in
  one fillet: at the exact radius with no note or information, the flat
  faces' areas the core's, the volume exact, each fillet within its time.
- OCCT lab case `3708-plate-rounded-top-then-bottom`: before the patch the
  second rounding fails on all three bodies, after it valid with the
  volumes 134345.840740, 46080.623374 and 249020.643277 (the exact ones,
  those of the one fillet). Of the lab's shared set (162 cases) nothing
  else changes; OCCT's blend and chamfer groups: nothing fixed, broken or
  changed.
- Report for OCCT: the rounded rectangle above with `BRepFilletAPI_MakeFillet`,
  its top outline rounded with 10, then its bottom outline: "Path failed".
