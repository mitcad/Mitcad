<!-- SPDX-License-Identifier: MIT -->
# The edge overflow's section near the body (3056)

mitcad#3056. Follows [0011 and 0013](fillet-edge-overflow.md) (the
rolling ball's edge overflow, across several faces). Back to the
[port's README](../README.md).

## Overview

- **3056** keeps the edge overflow's search for a start
  (`ChFi3d_Builder::StartSolOverflow`) from taking a section on unbounded
  surfaces whose contact lies farther from the body than the body is
  large and the ball is wide. Two cylinders of nearly parallel axes,
  about one ball apart in the section's plane, gave such a section
  millions of millimetres away, and the search then wandered onto faces
  the rounding never touches.

## 3056-chfi3d-overflow-section-near-its-faces

### The case

The `.f3d` import of a nut whose thread is a sweep along a helix: the
replay builds the sweep exactly (mitcad#2836), the sides that straight
profile edges along the axis sweep as cylinders, and one of them, the
inner wall of the thread's last turn, has its axis 9e-8 rad off the
nut's (the turns fused with a fuzzy value of 1e-5 mm). On the nut's rim
stands a fin 0.54 mm wide and 20 high: a lens between the nut's cylinder
of radius 25 and a cylinder of radius 5.185 about an axis 20.355 from the
nut's, bulging 0.54 out of it. The fin's top edge along its outer side is
rounded with 2; the file's own body (whose walls are B-splines, within
8.3 µm of the replay's) rounds, the replay's failed: "the rounding along
an edge stops part of the way where it rolls on an edge of a neighbouring
face".

The ball is wider than the fin's top, so no section touches both faces of
the edge, and the edge overflow's search (patches 0011 and 0013) goes on
from the top's contact across the top's inner edge, down the fin's inner
side (the nut's cylinder above the thread's groove), across the groove's
face and onto the next face beyond: the turn's inner wall, a cylinder of
radius 23.955. In the section's plane that wall and the fin's outer side
are two lines along the axis about 3.95 apart, so a ball of radius 2
touches both only where the 9e-8 tilt brings them exactly a ball apart:
the section on the unbounded surfaces was solved 3.3e7 mm up. Both
contacts lay outside their faces; the search crossed the fin's outer side
at its bottom edge onto the fin's foot, 20 mm below the edge, and the
start it set up rolled on that foot and the fin's top edge. Every walk
from it failed at once ("PerformSurf : Failed processing!",
`ChFiDS_WalkingFailure`).

On the file's body the wall is a B-spline, bounded: the section found no
solution there, and the search's rule for a face the ball touches at no
point made the fin's inner side roll on the top's inner edge, the ball
touching the fin's outer side: the rounding that builds (the fin's top
taken away, the strip below it kept).

### The change

In the search's `section` (on the faces' surfaces unbounded), a solved
section whose contact on either side lies outside the body's bounding box
enlarged by the box's own diagonal, the ball's diameter and the 3D
tolerance counts as no section. The search then goes on as for a face the
ball cannot touch, and on the exact wall the fin's top rounds as on the
B-spline one. Nearer sections are taken as before, however far they lie
from the faces they touch: the search goes on from them across the faces'
edges. (A plate 2 thick whose vertical edge is rounded with 5 over narrow
sides touches their planes 12 mm beyond them, 2.3 mm outside the body's
box enlarged by the ball's diameter.)

A first form refused a contact farther from its own face's bounding box
than the ball is wide. It broke OCCT roundings that MitCad's tests hold:
that plate (geometry.suite.fillet_overflow's rounding beside a round
corner, with and without a tab under it) and an `.f3d` import's rounding
of 8.7 along a wave band's top edges (cli.wavy_fillet_reported, the
roundings of three edges at a vertex then failing). The body's size is the
bound now: the nut's section lay 3.3e7 mm off a body about 80 mm across.

### Results

| Body | Before | After |
|---|---|---|
| the import's nut (87 faces, the replay's), its fin's top rounded with 2 | fails | 91 faces, 0.800 mm³ taken away, valid once healed |
| the file's state of the same nut (397 faces) | 401 faces, 0.8 mm³ | the same |
| the synthetic fin on a ring, its inner wall parallel | 12 faces, 0.780 mm³ | the same |
| the same, the wall tilted 9e-8 or 1e-6 rad | fails | as the parallel one |
| a plate 2 thick, a vertical edge beside a round corner rounded with 5 (with a tab under it) | 523.6550 mm³ (942.7960) | the same |
| the reported wave band's top edges rounded with 8.7 (each wave, both, a wave with an end, three edges) | built | the same |

The import: `db73863f`'s Fillet5 (item 137) is parametric and verified on
the replay's body (f3d.sweep_carried; since mitcad#5252 the design's row in
f3d.corpus_designs, which checks the whole design, the item among its
`carried:` items); the design's only fallback left was then an extrusion
whose profile names a curve its sketch no longer has (parametric since
mitcad#5091).

Test: geometry.port.3056 (`geometry/tests/port/p3056-overflow-section-near-its-faces.cpp`);
the lab's cases 3056-fin-on-ring-rounding, 3056-fin-on-thread,
3056-round-corner-plate and 3056-wave-band-top.
