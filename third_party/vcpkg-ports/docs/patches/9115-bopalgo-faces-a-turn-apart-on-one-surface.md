# 9115

[9115-bopalgo-faces-a-turn-apart-on-one-surface.patch](../../opencascade/9115-bopalgo-faces-a-turn-apart-on-one-surface.patch)

W-1115, booleans (MakeSplitEdges, MakePCurves, ProcessDE and the new FindFacesTurnsApart and MakePCurvesTurnsApart of
BOPAlgo_PaveFiller, BuildSplitFaces and FillSameDomainFaces of BOPAlgo_Builder, AreFacesSameDomain of
BOPTools_AlgoTools), after 6132, 7116, 7122, 8392, 8638 and 8770: of two faces that meet on one periodic surface object at
different turns of it, one is split on a copy of the surface, so that each has its edges' curves in its own turn. Before,
they shared one curve for each edge, and a cut gave its first body back whole, valid and without an error.

Test: geometry/tests/port/p9115-faces-a-turn-apart-on-one-surface.cpp (geometry.port.9115), OCCT alone.
test_part_past_the_turn has the ticket's two walls, 0 to 360 and 240 to 480 degrees on one cylinder, cut, common and fused
in both orders, with the arguments kept and with leave to change them. test_part_that_stands_out has edges and faces that do
not come near the other body, test_halves_that_close_the_turn two faces that only end together after a turn, test_ball is the
second geometry, with edges of no length at the poles, test_general_fuse the other caller.
test_part_within_the_turn_keeps_the_surface is the nearest case on the other side: nothing is copied there.
The before/after proof (`tools/occt-port-proof.py 9115`) is still to run.

On Linux, 1 January 2027, with a kernel that has the patch as it was but for one check (below): the reported body less its
input 5127.574971, and all of geometry.port.9115 green.

## The first wrong step

The body is a cylinder with a second one on it, its upper rim rounded with a radius of 21
(geometry.fillet_stacked_cylinders). The result has the wall on the input's own Geom_CylindricalSurface object, from
u = 4 pi / 3 to 8 pi / 3, and the input has it from 0 to 2 pi. Result less input:

| | Volume, mm3 |
|---|---|
| right | 5127.574971 |
| as it is | 83667.391310, which is the whole result |
| the result copied, its surfaces still those of the input | 83667.391310 |
| its surfaces copied too | 5127.574971 |

With radii of 20.5, 22 and 21.000000001 the result has a surface of its own there, and the cut is right. So the platform
decides only which surface the rounding takes, not what the cut does with it.

- An edge keeps one curve for a surface and a location (BRep_Builder::UpdateEdge), not one for a face.
- **MakePCurves** moves the curve of an edge that lies in a face into that face's range, and takes the curve of an edge on
  its boundary as it is. The piece of the result's wall from 2 pi to 8 pi / 3 is the input's from 0 to 2 pi / 3. It was left
  with its two arcs in the one turn and its straight edges, at 2 pi / 3 and 0, in the other.
- BOPTools_AlgoTools3D::PointInFace finds no point in such a piece (error 2). AreFacesSameDomain answered "no", the answer for
  two faces that do not coincide, though the two have the same four edges.
- The face that keeps the surface can have the other one's seam inside it, as the part does where it is the first argument.
  That piece of the seam has two curves on the surface, at 0 and at 2 pi, and MakePCurves asks only for the one of the
  forward edge. The first version of the patch left both: the part's piece from 2 pi to 8 pi / 3 took the one at 0, and
  common and fused were not valid (4188.790205 of 2094.395102 and 10471.975512 of 8377.580410). MakePCurvesTurnsApart now
  leaves only the curve in the range of the face that keeps the surface; the other face has both on its copy.
- With the arguments to be kept, that seam is never an argument's own edge: its face lies on a copy, and MakeSplitEdges makes
  all edges of such a face anew. MakePCurvesTurnsApart checks it all the same, and this check is what the run on Linux did
  not have yet.

## What the patch does not do

- Two faces a turn apart whose surfaces are equal but two objects were right before and are as before.
- Which of the two faces gets the copy depends on the order of the arguments. In a fused body its pieces lie on a surface
  object of their own beside those of the other face. Planes, cylinders, cones, spheres and tori are compared by their
  geometry when faces are merged afterwards; two periodic B-spline surfaces are two there.
- BRepFeat_Builder splits its faces itself and does not take the face on the copy.
- Where the arguments may be changed, an argument's own seam that nothing splits can lose its second curve on the shared
  surface. The result is right; the argument is not to be used again.
