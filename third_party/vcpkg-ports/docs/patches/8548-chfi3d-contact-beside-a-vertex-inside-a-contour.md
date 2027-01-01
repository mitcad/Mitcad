# 8548

[8548-chfi3d-contact-beside-a-vertex-inside-a-contour.patch](../../opencascade/8548-chfi3d-contact-beside-a-vertex-inside-a-contour.patch)

W-548, the whole face of mitcad#8064's report from 0.95 to 0.01 (ChFi3d_ContactOffVertex and
ChFi3d_Builder::ComputeData in ChFi3d_Builder_6.cxx), after 8519: where a contour passes a vertex, a contact that
the walk put on it from farther off than the tolerance goes back to its edge, before the next face is looked for, and
so does the start of the piece that goes on from there. The end of the walk's line gives up the vertex too, or
StoreData would fill the contact from it again. Before, the rounding's edges ended off that vertex, or the blend did
not go on past it.

Test: geometry/tests/port/p8548-contour-round-a-blunt-tail-on-a-long-loft.cpp (geometry.port.8548), OCCT alone:
both long edges of a thin wing's end face in one contour, 0.95 at the front and 0.01 or 0.005 at the tail, begun by
either side, on lofts 380 and 80 long that are the same surface.
The before/after proof (`tools/occt-port-proof.py 8548-chfi3d-contact-beside-a-vertex-inside-a-contour`) is still to run.

## Measured

With the kernel of kernel-check (K55), without the patch:

| Loft | Radius at the tail | Contact on the wing's side at the tail | Result |
|---|---|---|---|
| 80 | 0.01 | on the trailing edge, 0.0098 from the vertex | takes 4.404671, tolerance 0.0001 |
| 380 | 0.01 | put on the vertex | takes 4.404666, tolerance 0.0108, edges end 0.0098 off their vertex |
| 80 or 380 | 0.005 | put on the vertex | takes 4.38835, tolerance 0.0058, edges end 0.0049 off their vertex |

OCCT's own check calls all of them valid; MitCad refuses a result whose edges end so far off. On the reported wing
the result was not closed, or closed and unclean, by the side the contour began with.

With the patch, tried before a kernel had it: the test's program held ChFi3d_Builder_6.cxx with the patch and led the
library's ComputeData to it (kernel-check 8613). Every edge ends within 0.00006 of its vertex, for all four, begun by
either side:

| Loft | Radius at the tail | The nearest vertex to the tail | Result |
|---|---|---|---|
| 80 | 0.01 | 0.00982 | takes 4.404671, tolerance 0.000105 |
| 380 | 0.01 | 0.00982 | takes 4.404666, tolerance 0.000105 |
| 80 | 0.005 | 0.00491 | takes 4.388358, tolerance 0.0001 |
| 380 | 0.005 | 0.00491 | takes 4.388353, tolerance 0.0001 |

With only the end of the first piece put back, and not the start of the second, the new vertex kept a tolerance as wide
as its way to the old one (0.0098).
