# The ball rolling on a cliff before tangent faces beyond: 3689

A rounding of a convex edge whose face beside it is narrower than the
rounding reaches on it, where that face's far edge is a sharp convex edge
(a cliff) and the faces past it go on tangentially to a face the ball
would touch (mitcad#3689). Part of the
[edge overflow](fillet-edge-overflow.md) work (0011, 0013) and of
[the rolling ball](fillet-rolling-ball.md). Back to the
[port's README](../README.md).

## The case

A knob revolved about its axis (the first link of the `.f3d` fallback
chain): a tube, a flange out to radius 7.5 whose top rim is chamfered 3
and whose side is rounded with 10 into that chamfer, so that a strip of the
chamfer 0.07 wide is left beside the top and the large rounding goes on
from the strip tangentially; a counterbore of radius 4 leaves the top a
ring 0.5 wide (radius 4 to 4.5). The counterbore's rim is rounded with 1.

The ball touching the counterbore's wall has its centre at radius 5; its
contact on the top's plane would lie at radius 5, 0.5 past the ring. The
stored design's rounding is the ball rolling on the ring's outer edge: its
centre 0.866 below the top, the ring taken away, the strip and the large
rounding kept, 3.2757 mm³ taken away (the section between the wall, the
ring's plane and the ball's arc, revolved: 3.2757274 exactly).

0013's overflow crossed the ring's outer edge onto the strip, found the
ball's contact on the strip's cone past its far edge, crossed that edge
too (the large rounding continues the strip tangentially) and took the
ball touching the large rounding: its centre 2.17 below the top, the ring,
the strip and part of the large rounding taken away, 41.75 mm³. The
existing cliff rule (a side whose ball would touch the face just beyond a
sharp convex edge rolls on that edge) did not apply, as the ball touched a
face further on.

## 3689-chfi3d-ball-rolls-on-a-cliff-before-tangent-faces-beyond

`ChFi3d_Builder::StartSolOverflow`: a side that crossed a sharp convex far
edge of the spine edge's own face (`convex`) remembers that edge (`cliff`,
with the faces on both sides and the crossing's parameter) while it goes
on across edges where the faces continue each other tangentially; where
its ball then touches a face further on, the side rolls on the cliff, as
it did where the ball touched the face just beyond it. A side that crosses
an edge where the faces do not continue each other forgets the cliff, and
the search goes on as before.

On the knob the start rolls on the ring's outer edge and the walk goes
round the closed rim on it: valid, the faces the body had (the ring
replaced by the rounding), 3.28 mm³ taken away.

The test is `geometry/tests/port/p3689-ball-rolls-on-a-cliff.cpp` (ctest
`geometry.port.3689`), the lab case `3689-rim-rolls-on-sharp-far-edge`
and the design's narrow test in `f3d.corpus_designs`
([opencascade-patch-tests.md](opencascade-patch-tests.md#3689)).
