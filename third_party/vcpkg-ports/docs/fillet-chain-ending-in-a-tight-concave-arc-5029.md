# A concave chain ending in an arc tighter than the ball: 5029

mitcad#5029: a concave rounding whose tangent chain ends in an arc of a
pocket's corner rounded with less than the rounding's radius. No ball of
the radius touches that corner; the rounding of the edge before the arc
runs on straight through the corner and is cut by it. The interior case
(the chain going on along the other wall past the corner) is 1380's in
[fillet-three-face-corner-1380.md](fillet-three-face-corner-1380.md), where
the corner's own ball closes the gap; the ride on a narrow face's far edge
is 0011's in [fillet-edge-overflow.md](fillet-edge-overflow.md). Back to the
[port's README](../README.md).

## The case

A lid of a `.f3d` design (a backup corpus design, Fillet7 of the lid): a
pocket whose corner is a concave cylinder K of radius 2, tangent to its
walls, and a cap 3 high in that corner (a quarter disc of radius 2 filling
the corner and a strip 2 by 1 along one wall). The cap's top edges along
the wall (a line of 1) and along K (the quarter arc) are one tangent chain,
rounded with 2.5, on both sides of the lid (mirror images).

- No ball of 2.5 touches K: its centre would run round K's axis at a
  radius of 2 - 2.5 < 0.
- Along the line the contact on the cap's top would lie 2.5 from the wall,
  past the cap's far edge 2 away: the ball rides on that edge (0011's
  overflow), its centre 2.5 from the wall and sqrt(6) above the top, and
  the cap's top is taken away.
- The chain ends at the arc's far end, where the cap's far edge meets the
  other wall.

OCCT walked the blend on round the arc and failed at the corner at the
arc's far end (`PerformMoreThreeCorner`: an edge met twice); MitCad's
fillet gave a self-intersecting wire on each side alone and an open body
for both.

The stored body after the rounding: per side one face more (the cap's top
replaced by two faces of the same cylinder of radius 2.5, its axis
parallel to the line), two edges and one vertex more, 2.675 mm³ added
(5.350 for both, 7880.240 to 7885.590 mm³). The cylinder runs on past the
line's end over the quarter disc, cut by K, up to the arc's far end, where
the cut meets the cap's far edge: integrated, the strip's part adds
1.2318569 and the corner's 1.4431596 mm³.

## 5029-chfi3d-chain-ending-in-an-arc-tighter-than-the-ball-runs-on-straight-through-it

- `ChFi3d_Builder::SplitAtTightConcaveArcs` (1380) also takes an open
  chain's end edge that is such an arc (`ChFi3d_TightConcaveEndArc`: the
  edge between the chain's common face U and a concave cylinder K of a
  radius below the rounding's, K tangent at the arc's vertex, along a line
  along its axis, to the face beyond the next edge of the chain) out of the
  contour; the run before it ends at the arc's vertex with
  `ChFiDS_Tangent`. Chains of two edges are looked at too (1380 needs
  three: an arc between two runs). `ExtendAtTightConcaveArcs` lets such an
  end run on past its vertex by two radii, as at 1380's corners
  (`ChFi3d_TightConcaveArcPastEnd`). `PerformTightConcaveCorners` finds no
  stripe at the arc's other vertex and leaves the end alone.
- `ChFi3d_Builder::RolledCutByTightFaceAtEnd` (new, among the ends tried
  after the walk, after `RolledEndCutByEndFace`): at such an end, where the
  stripe's last piece rolls on an edge Er (the cap's far edge) and its
  contact on the other face N (the wall) leaves N across an edge E onto K,
  tangent to N there, and K holds the vertex A of Er ahead (the arc's far
  end), the blend is walked on from the piece's end section with N's
  surface unbounded, still rolling on Er, up to A, as `RolledCutToEnd`
  walks. That piece is cut by K from E up to A, section by section (the
  cut starts where the blend and K are tangent, 1530's
  `ChFi3d_CutBySections`), by `ChFi3d_KPartCutPiece`; the stripe ends in
  the point A with `ChFiDS_FreeBoundary`, no corner at the spine's end.
  The piece over the corner is a face of its own, as in the stored body.

In the OCCT lab (case `5029-cap-in-a-pocket-corner-tighter-than-the-ball`):

- the file's state before the rounding (4 nm off the import's replay
  before it), both chains: valid, 129 faces as the file's state after it,
  7885.5906 mm³ against the file's 7885.5905, the volume of the symmetric
  difference with the file's body 0.0000 mm³; each chain alone valid,
  2.675 mm³ added on either side;
- the replay's body before the rounding: valid, 5.3500 mm³ added;
- another version of the design (its item 77, the strip 4 long): on the
  file's state valid, 149 faces and 8803.9733 mm³ as the file's state
  after it, the symmetric difference 0.0000 mm³; on the replay's body
  12.7412 mm³ added (the file 12.7413);
- the synthetic pocket corner and cap at radii 2.5, 2.2 and 3.5: valid,
  the volumes added within 1e-4 of the integrated ones.

Each side has one edge and one vertex more than the stored body: the edge
between the wall and the strip's end face keeps the cap's old top vertex
where that face grows up to the rounding. That is the end of a ride on a
narrow face's far edge as OCCT makes it (a ledge 2 by 1 against a straight
wall, without the corner, rounded alone, has it at both ends), not this
patch's piece. Port patch 5082 makes that edge whole
([fillet-edge-overflow.md](fillet-edge-overflow.md#5082-chfi3d-ride-end-face-edge-with-the-wall-grown-whole)):
with it the design's state gives the file's 337 edges and 210 vertices,
and the other version the file's 403 and 256. A ledge of that width and length rounded with
exactly 3 failed to start, with or without the corner, while 2.9 and 3.1
built: the start's search took the wall's start point from a ball it
rejected, which at the cap's height touches the wall exactly on the rounded
edge. Port patch 5081 (mitcad#5081) fixes it; its test rounds this cap
with 3.0 (3.3671 mm3 added, as the integral above gives).

## Reports and tests

- `geometry.port.5029`
  (`geometry/tests/port/p5029-cap-in-a-pocket-corner-tighter-than-the-ball.cpp`):
  the synthetic pocket corner and cap rounded with 2.5, 2.2 and 3.5: valid,
  one face more, the cap's top gone, the volume added the integrated one
  within 1e-4.
- The design's row in `tools/cli/f3d-designs/` (`f3d.corpus_designs`):
  Fillet7 (#75) parametric.
- Report for OCCT: the synthetic case above, OCCT alone.
