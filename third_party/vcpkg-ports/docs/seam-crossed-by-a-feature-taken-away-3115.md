<!-- SPDX-License-Identifier: MIT -->
# A seam crossed by a feature taken away: the rim merged, the seam drafted (3115)

mitcad#3115. Back to the [port's README](../README.md).

## Overview

- **3115** keeps a body whose feature crossed the seam of a cylinder or a
  cone usable once `BRepAlgoAPI_Defeaturing` has taken the feature away:
  the merge of the rim's pieces keeps the rim on its own circle (it was on a
  circle through three points of a piece of 1e-5, with a tolerance of
  0.23), and the draft places the vertex Defeaturing leaves on the seam at
  its height (it went past the rim's own vertex and the draft failed).

## 3115-seam-crossed-by-a-feature-taken-away-merge-and-draft

1. `ShapeUpgrade_UnifySameDomain::MergeSubSeq` merges a chain of edges on
one circle. Where the chain closes and its first edge does not start at the
circle's parameter 0, it built the merged edge's circle with
`GC_MakeCircle` through the first edge's start, middle and end. Where that
edge is short the three points lie almost on a line, and the circle through
them is far from the edges' own. Now, where that circle leaves an edge of
the chain (its ends or middle) by more than the edge's tolerance, the
merged edge lies on the edges' own circle instead, turned about its axis so
that it starts at the first edge's start and runs the way the chain runs
(the axis reversed for a reversed first edge). Where it holds every edge
within its tolerance it is kept as before: putting every closed chain on
the exact circle moved an Offset Face result on a reported design
(cli.offset_face_shell_roundings_reported, bundle-dev-302) by 4e-6 of its
volume, past its expectation.

The case: a cylinder of radius 20 by 60 joined with a 4.8 mm square pad,
4.8 high, on its top, turned 45 degrees, whose corner is 1e-5 past the top
rim at the cylinder's seam (the stress corpus's item behind it). Taking the
pad away, Defeaturing's last step (`SimplifyResult`, this merge) joins the
rim's pieces, the long arc and two arcs of 1e-5 either side of the seam
vertex where the pad's corner was, into one closed edge from the seam. The
body's tolerance went from 1e-7 to 0.229, and MitCad's draft past features
(mitcad#3080), cutting the plain cylinder out of the pad's body to find the
pad's region, got the whole body and refused. With the patch the plain body
keeps 1e-7 and the cut gives the pad (110.592 mm3); the same for a cone
frustum (3 to 0.5 by 1000) with a 0.12 pad 1e-6 past its rim and three
holes in its top (the pad's 0.001728 and the holes' 0.009425 mm3).

2. `Draft_Modification::Perform` places a vertex for which no edge of
another face gives a curve to cut (`Choose` fails: a vertex that only joins
two pieces of one edge) at the nearest point of the edge's new curve. On an
edge the draft tilts that point lies along the curve from the vertex's
height. The case: a cone frustum (1000 to 400 by 2000) whose blind hole of
96, 400 deep, broke out 1e-5 past its top rim at the seam. Taking the hole
away, Defeaturing keeps the input's vertex where the hole's wall met the
seam, 3.3e-5 below the rim (the seam stays two edges); drafted 3 degrees
about the bottom, that vertex went to the tilted seam's nearest point, 26
mm past the rim's own vertex, the piece between them ran backwards and the
draft failed ("Impossible edge recomputation"). The draft keeps each
point's height along the pull direction: where every face was added with
one pull direction (`Add` keeps it) and the edge's new curve crosses the
plane through the vertex square to it at a point, the vertex goes there;
else to the nearest point as before. With the patch the cone drafts valid,
of the drafted frustum's volume. A fresh cone of the same size, whose seam
is one edge, drafted before as well.

Test: geometry/tests/port/p3115-features-taken-away-at-a-seam.cpp (ctest
geometry.port.3115), OCCT alone: the cylinder with its pad and the cone
with its pad and holes, the features taken away with
`BRepAlgoAPI_Defeaturing`: valid, tolerance under 1e-6, three faces, the
cuts giving the pad (and the holes); the cone with its hole taken away and
its side drafted with `BRepOffsetAPI_DraftAngle`: valid, of the drafted
frustum's volume. In the OCCT lab: case 3115-closed-circle-chain-at-a-seam
(the three bodies) and 3115-stress-bodies-features-taken-away (MitCad's
own bodies of the cylinder's and the cone's design: 0.23 and 4.4e-4, the
whole body as a region, without the patch). MitCad:
geometry.draft_hollows_and_seams.
