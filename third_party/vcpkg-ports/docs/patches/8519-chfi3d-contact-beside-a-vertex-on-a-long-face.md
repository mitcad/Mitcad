# 8519

[8519-chfi3d-contact-beside-a-vertex-on-a-long-face.patch](../../opencascade/8519-chfi3d-contact-beside-a-vertex-on-a-long-face.patch)

W-519, the kernel's part of mitcad#8064 (ChFi3d_ContactOffVertex, new, and ComputeData in
ChFi3d_Builder_6.cxx): a contact that ends beside a vertex on a face whose parameters are much coarser
than millimetres is no longer put on that vertex while the other contact ends on its own edge.

Test: geometry/tests/port/p8519-rounding-as-narrow-at-its-end-as-its-vertex-is-wide.cpp
(geometry.port.8519), OCCT alone. A blunt wing lofted over 380 mm, cut by a bent wall and then by a plane
through the tail of that end face; the end face's long edge on the part that is left is rounded. Each
result is valid and takes what the same rounding takes on the same surface lofted over 80 mm, within
0.001 mm3. test_taper_ending_at_the_tail is the reported case, 0.95 to 0.01;
test_wide_taper_ending_at_the_tail 1.3 to 0.01, wider than half the front;
test_taper_beginning_at_the_tail the other half of the wing, where the rounding begins at the tail;
test_narrow_bevel a chamfer of 0.01 all along, where the contact on the long face comes to its edge
first. The before/after proof (`tools/occt-port-proof.py 8519`) is still to run.

## The cause

BRepBlend_Walking::Recadre takes a contact for the vertex of the edge it reaches when it lies within the
vertex's tolerance along the edge or within `toler(1)`. That is BlendFunc_EvolRadInv::GetTolerance's
`csurf->Resolution(1e-4)`: csurf is the edge's curve in the face's (u, v), so the 1e-4 are parameters and no
length. A loft's parameters run from 0 to 1, and over some 300 mm that is more than 0.01 mm. The reported
contact ended 0.00997 mm from the vertex, 0.000077 in v. The end face is an extrusion, whose parameters
are lengths: its contact, as far from the vertex, stayed on its edge. With one contact at the vertex and one
beside it the rounded edge stayed in the side face, which did not close.

The vertex's own tolerance is no part of it. It is 0.00069 mm in the reported body; the 0.011 mm that the
failed result showed were written by the failed rounding. In a trial a vertex of 0.011 mm moved both contacts,
and the result was valid.

## Measured

A trial (31.12.2026) on the kernel of kernel-check, K55: ChFi3d_Builder_6.cxx led to a copy with this patch,
its rule switched on and off. **The patch itself has not run in the kernel yet.** Volumes taken, in mm3; "short"
is the loft over 80 mm.

| Part of the long wing, radii | Without | With | Short |
|---|---|---|---|
| upper half, 0.95 to 0.01 | not valid, takes nothing | 2.205174 | 2.205173 |
| upper half, 1.3 to 0.01 | not valid, takes nothing | 3.839167 | 3.839793 |
| upper half, 0.3 to 0.01 | not valid, takes nothing | 0.222688 | |
| upper half, 0.02 to 0.01 | not valid, takes nothing | 0.001532 | valid |
| lower half, 0.95 to 0.01 | not valid, takes nothing | 2.205169 | 2.205168 |
| lower half, 1.3 to 0.01 | not valid, takes nothing | 3.852489 | 3.852478 |
| whole wing, 0.95 to 0.01 | 2.205173 | 2.205173 | |
| whole wing, 1.3 to 0.01 | 3.941596 | 3.941596 | |
| whole wing, 0.02 to 0.01 | not valid, takes nothing | 0.001531 | |
| whole wing, both edges in one contour, 0.01 at the tail | 3.554427 | 3.554427 | 3.554427 |

88 runs of other patches' tests gave the same with the rule and without it: those about the ends of roundings (3782,
3798, 6309, 7273 and others) and those that round lofts and spline faces. Two failed or ran out of the trial's
time both ways: 8302's, and one of 2968's.

## What was tried and not kept

Not taking the vertex in ChFi3d_FilCommonPoint at all repairs the halves too. On the whole wing the walk then
goes on past the tail onto the lower side, and at 0.95 the kernel crashed there (BRepBlend_Line::Point, called
from ComputeData). The patch therefore leaves the walk as it is and puts the contact back afterwards. The
same crash is there without any patch on the wing lofted over 80 mm, whole, at 0.95 to 0.01.
