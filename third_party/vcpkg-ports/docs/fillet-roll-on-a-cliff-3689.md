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

## Past a concave edge, and no ball touching beyond (mitcad#3990)

A post revolved about its axis (the seventh link of the fillet and
chamfer fallback chain): a flange 1 thick (radius 6.95) under a post of
radius 5.95, which widens to a disc of radius 7.5 1.1 above the flange.
The post's foot is chamfered 1, so the chamfer's cone runs from the
flange's outer top edge up to the post and the flange keeps no top. The
flange's bottom rim is rounded with 2: the ball touching the bottom and
the side would touch the side 1 above its top edge.

The side crosses that edge (a cliff, 45 degrees) onto the cone; the cone's
contact with the ball lies past the cone's far edge, which is concave (the
post's wall turns back up), and the side crosses it onto the post's wall.
There the ball in the corner of the post's wall and the cone (centre at
radius 3.95) touches the wall only at that edge and counts as touching no
face. The cliff had been forgotten at the concave edge, and the side
rolled on the last edge it crossed, the corner at the post: the side and
the cone taken away, 89.949 mm³ (MitCad refused that and fell back to a
ring that cut the cone, 32.33). The stored design's ball rolls on the
side's top edge: centre at radius 6.95 - sqrt(3), 2 above the bottom, the
side taken away, the cone kept, 20.7021 mm³ (20.70215 integrated).

The patch now keeps a cliff across concave edges after it too (a ball
touching a face beyond them lies deeper behind the cliff) and forgets it
only across another sharp convex edge; and where the ball past the cliff
touches no face, the side rolls on the cliff, not on the last edge it
crossed. The flange's rim: valid, 7 faces as before it, 20.7020 taken
away.

Past a concave edge the rule of the first section (a ball touching a face
further on rolls on the cliff) does not apply: there the ball touching a
face beyond is the blend's, as before the patch. The bundle check showed
why: a boss's foot on a ring 0.5 wide and high, rounded with 2, crosses
the ring's top edge (a cliff, for the ball outside the solid) and its side
onto the plate across a concave edge; the ball touching the boss and the
plate is the rounding, the ring vanishing in it (rolled on the ring's
edge it cut into the plate: 6.73 filled against 21.13). And a window's
end with strips 0.5 wide at both sides, the face between them turning
back by 0.35 degrees to the second strip 0.003 behind a sliver: each
rounding rolls on its own strip's far edge (2.914 taken away; with the
rule past the concave edge 7.386). The patch marks a cliff kept across a
concave edge (`cliffTurned`) and takes the touching ball there.

The same geometry as the flange's is patch 0152's test (a disc 6.95 by 1
under a 45-degree bevel to a neck of 5.95, its bottom edge rounded with
2, the closed rounding starting at the seams' vertex). That test expected
the ball in the corner of the bevel and the neck (89.95 taken away, the
side and the bevel gone), which is what OCCT built when 0152 was written;
the stored design of mitcad#3990 shows the ball rolling on the side's top
edge, and the test now expects that (20.7021 by Pappus, the bevel kept).
The rounding still starts at the vertex where the side's and the bevel's
seams start, which is 0152's case.

Its test is the second function of the same port test
(`test_flange_rim_rolls_on_the_side_edge`), the lab case
`3990-flange-rim-rolls-on-chamfer-edge` and the design's line in
`f3d.corpus_designs` (content id 52b938d4).
