# 8122

[8122-brepmesh-cone-seam-s-sides-told-at-the-edge-s-start.patch](../../opencascade/8122-brepmesh-cone-seam-s-sides-told-at-the-edge-s-start.patch)

W-724 (the review of mitcad#8122), meshing (SeamEdgeAmplifier::splitEdge in BRepMesh_ModelPreProcessor.cxx):
the two sides of a cone's seam are told apart at the start of the edge's own range. Before, the parameter
curve was asked at its first parameter, -2e100 for a line without ends; a line that leans by a rounding error
is 2e84 away there, each side of the seam got the other's points and the cone had no triangles.

Test: geometry/tests/port/p8122-cone-seam-sides-told-at-the-edge-s-start.cpp (geometry.port.8122), OCCT
alone: the reported cone and a longer one, the seam straight and leaning to either side, the wire begun at
each of its edges.
The before/after proof (`tools/occt-port-proof.py 8122`) is still to run.

## Measured

All on 31.12.2026, with kernels without the patch unless it says otherwise.

The test (K99.4, job 8960) fails: a seam that leans by 1e-16 to either side, the wire begun at two of its four
edges, has no triangles. The reported cone (radius 9.5 to 11.5 over 2 mm, 186.6 mm2) fails at 0.05 mm and
0.349 rad and at 0.1 mm and 0.2 rad, not at 0.1 mm and 0.349 rad. The straight seam never fails.

The cause, in the same run: at 0.05 mm and 0.2 rad the same leaning lines, only trimmed to the edge's range so
that their first parameter is the edge's start, give 186.4 mm2 where the endless ones give nothing.
Delabella's algorithm fails in the same cases as the default one.

Rings of the reported measures written as STEP text and read again (job 8909): with the ring tilted or the seam off
the axes of the file, the valid cone had no triangles at 0.05, 0.02 and 0.01 mm at 0.349 rad, nor at any
of the seven deviations from 0.3 to 0.01 mm at 0.2 rad. These are the settings at which the report has it fail.

With the patch (K102, job 8970) the test passes: every case above has its triangles. app.view_chamfer_rings
passes too, 185.96 of 186.60 mm2 for both rings with the view's settings and no second attempt.

## Not covered

The reported file itself has not been meshed; it is not among the private test files. A whole housing of its
measures, made here and written to STEP and read again, was meshed whole in all placements without the patch
too, so it shows nothing. app.view_chamfer_rings therefore gives the cones of that housing the leaning seams
and meshes them with the view's settings.
