# 9310

[9310-intpatch-walked-line-of-one-point-left-out.patch](../../opencascade/9310-intpatch-walked-line-of-one-point-left-out.patch)

W-1310, sections of two parametric surfaces walked from given points (IntPatch_PrmPrmIntersection.cxx): a walked line of
which IntWalk_PWalking::PutToBoundary leaves one point is left out. Before, it went on to IntPatch_RstInt::PutVertexOnLine,
and Common of two bent tubes, the side of each in two faces, 5e-9 mm apart and one border 0.0013 mm beside the place, ended
in a segmentation fault in IntPatch_WLine::ComputeVertexParameters.

Test: geometry/tests/port/p9310-walked-line-of-one-point.cpp (geometry.port.9310), OCCT alone. test_reported_row: Common in
both orders and Cut. test_rows_beside_it: the nearest gaps and borders, tubes at a right angle and one as a B-spline, whose
walks always start from given points; they have to come to an end, and their volumes are printed.
Lines of two points and more go on as before; geometry.port.8280 and geometry.port.8631 have such sections.
The before/after proof (`tools/occt-port-proof.py 9310`) is still to run.

## Measured

On Linux, 1 January 2027, with a kernel built with a release's flags (`No_Exception`: no range checks). The walk went from its
first point (0.000058, 0.000003, 1.0) 0.0028 mm out and back to it, three points, and one was left. With such a line left out
the run that crashed goes on, and the Common is 7.5354 mm3, which is right.

## What is not shown

- The last step. By reading, IntPatch_PolyLine::Point asks a line of one point for its second. How
  ComputeVertexParameters then comes to a point that is not there was not found by reading.
- Whether another port patch brings such a walk in. The kernel of 0.99.0 did not crash in the same run.
