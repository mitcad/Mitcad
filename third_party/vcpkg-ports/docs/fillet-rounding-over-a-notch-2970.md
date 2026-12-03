<!-- SPDX-License-Identifier: MIT -->
# A rounding of a loop that a narrow notch breaks (2970)

mitcad#2970. Follows [0700](../README.md) (blends of two stripes joined
over a narrow face they roll over). Back to the
[port's README](../README.md).

## Overview

- **2970** lets the rounding of a rim that a notch narrower than the ball
  breaks run on round the rim over the notch, the notch's walls cutting
  it. Three faults stood in the way, each hiding the next: the walk
  stepped over the notch, a truncated line kept an extremity beyond its
  new end, and the join over a narrow face paired the ends of two
  stripes only, not the two ends of one.

## The case

A torus of 30 by 8 about z, cut to its upper half at z = 0: a ring with a
flat face, its inner rim at radius 22 and its outer rim at 38 (the torus's
outer equator). A boss of 0.95 by 1.9 stands below the flat face beside
the torus's seam (its side 0.00001 clear of the plane y = 0), and a notch,
a cylinder of 0.7 about (0, 38) and 3 deep, is cut into the outer rim. The
outer rim is two edges, from one of the notch's vertices round to the
torus's seam and on to the other, one chain (they meet tangentially at
the seam's vertex); the notch's edge on the flat face closes the loop.

Rounded with 0.8, the ball touches the flat face at radius 37.155 and the
torus 0.889 up. The notch reaches in to 37.3: the ball's contact on the
flat face runs under it, and only the contact on the torus is broken (a
gap of 1.4 mm). The rounding should run round the whole rim, the notch's
walls cutting it; the notch's own edge lies under the ball (its rounding
is no part of the result).

The rim's edges alone, the notch's edge and the inner rim with them,
failed at the notch's vertex: "the geometry kernel cannot end the
rounding at a vertex: an edge at the vertex has no curve on a face the
corner takes it on" ("Failed to get p-curve of edge" in
PerformMoreThreeCorner, reached from PerformOneCorner through
PerformIntersectionAtEnd). The curves were there: the corner was the
wrong construction.

## 2970-chfi3d-rounding-runs-on-over-a-notch-in-its-loop

### The walk stepped over the notch

BRepBlend_Walking classifies the points it reaches on their faces. Along
the rim its steps grew to 5.9 mm (MaxStep, 5 % of the chain's 237 mm per
edge); the notch's gap in the torus's contact is 1.4 mm, and a step from
91.6 degrees to 82.6 went over it. The walk ran on round the ring, the
stripe's first piece ending 30 degrees beyond the notch, past the other
end.

`BRepBlend_StepOverCut`: a step whose two points lie inside their faces
but whose segment in a face's parameters crosses that face's boundary
(its arcs, seams and degenerated edges left out) and runs outside the
face between two of its crossings went over a cut-out. It is too large:
halved like any step too large, it ends in the cut-out, where the walk
reframes on the arc it crosses (the notch's wall's edge with the torus,
at 91.05 degrees). A step across a periodic surface's period is no
segment of it and is not tested. The arcs are taken as polygons of 64
sides (a line as itself), and a crossing counts only where the face's
own classification puts the point between two crossings outside: a
polygon's chord may cross a segment the arc does not. A first form
intersected the segment with each arc exactly (Geom2dInt_GInter); on a
stress item's spline face (a fillet of 90 round a square notch in a
spline outline) its subdivision recursed for seconds a step, the fillet
taking 32 s instead of 2.4.

### A truncated line kept an extremity beyond its new end

ComputeData then prolongs the walk past the end, the side on the arc
unclassified, until the other side reaches an edge too: the flat face's
contact never does, and the walk ran 28 mm on. Two truncations cut the
line back to the arc (ChFi3d_CutSingularExtension and the cut of an
incomplete prolongation). UpdateLine resets the line's extremities after
each, where they lie beyond its new end. It set them with
BRepBlend_Extremity's overload for an extremity on a curve,
SetValue(P, W, Param, Tol), passing (P, U, V, Tol): the extremity's
parameter on the guide became the surface's V, 0.111 on the torus and
32.4 on the plane. The second truncation's first point lay at -0.0013 on
the guide (the spine starts at 0); UpdateLine compared it with 0.111 and
32.4, took the extremities for within the line and kept them where the
first truncation had left them, 30 degrees on. StoreData puts the
surface's corner poles at the line's extremities: the contact's curve
started 30 degrees away from its curve on the torus, the two lay 19.8 mm
apart, the piece's tolerance became 39.6, and the end of the piece on the
torus's seam, 0.89 from the seam's vertex, was taken for that vertex. The
next piece, from the seam on, found no face beyond a vertex and was not
walked.

UpdateLine now sets the extremities on the surfaces,
SetValue(P, U, V, Param, Tol), with the point's parameter on the guide.

### The two ends of one stripe over the notch

The stripe now runs from one of the notch's vertices round to the other,
both ends on the torus and the flat face, the notch's wall (a narrow
face) between them and its edge on the flat face under the ball: the case
of 0700's JoinOverNarrowFaces, which walks one end's blend on over the
narrow face to the other end's piece, the narrow face cutting it, and
drops the stripes under the ball. It paired the ends of two stripes only.
It now also pairs the two ends of one stripe, the first with the last,
where each lies on a piece of its own (the stripe has two pieces or more;
of one piece both ends would be one SurfData, which the join changes at
both ends).

### Result

In the OCCT lab (case 2970-notched-ring-rim-rounded, the body built in
DRAW): the outer rim's two edges, or either one (the other is in its
chain), rounded with 0.8 give one valid solid that takes away 38.3822
mm3: the section between the flat face, the torus and the ball swept
round z (Pappus, 38.5926) less what of it the notch had taken (its height
at each radius times the notch's arc there, 0.2103). With the notch's
edge and the inner rim (22.6540) the result takes 61.036. DRAW's `blend`
and `mitcadblend` (MitCad's settings, the contours stopped at turns) give
the same. Before the patch every one of
these failed at the notch's vertex. The notch's edge alone stays invalid,
as before: its own rounding, wider than the notch, is another case.

DRAW's `vprops` at its default precision gives these results 2.6 mm3 too
little (18912.504 for the outer rim); with 1e-9 or measured as what a
boolean takes away it gives the integrated values.

### The stress corpus

Of its 272 items that failed in a fillet or chamfer on dev before the
patch, 27 build correctly with it (13 of 27 "the computation of the
rounding along an edge fails", mostly spline outlines whose edge chain
turns round a corner; 7 of 16 "the distance may be too large" chamfers;
4 of 22 roundings wider than the face beside their edge; the rest one or
two each). None that built before fails.

Not solved: three items, a fillet of 90 round the top of a spline
outline cut by a square notch 150 wide and 76 deep (the ball's contact
on the top passes under the notch, as on the ring), were refused at once
and now take 20 to 70 s before the same refusal. The walk now ends at the
notch's side walls, but the notch has three walls and no one face holds
both of the rounding's ends, so JoinOverNarrowFaces does not apply; the
corners at the two ends return an open shell, and MitCad's healing of it
(ShapeFix_Wire::FixIntersectingEdges, the 2D intersection of its edges)
takes the time. A join over a chain of narrow faces (the notch's three
walls) is what this case needs.

## Reports and tests

- geometry/tests/port/p2970-rounding-over-a-notch-in-a-ring-rim.cpp
  (ctest geometry.port.2970).
- tools/cli/tests/fillet_notched_ring_rim.json (ctest
  cli.fillet_notched_ring_rim): the body built with MitCad's commands and
  both loops rounded in one fillet.
- [opencascade-patch-tests.md](opencascade-patch-tests.md#2970).
