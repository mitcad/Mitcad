# 8496

[8496-bopalgo-rounding-tangent-to-a-curved-wall-not-grown-over-it.patch](../../opencascade/8496-bopalgo-rounding-tangent-to-a-curved-wall-not-grown-over-it.patch)

W-496, defeaturing (SidesToGrow in BOPAlgo_RemoveFeatures.cxx, RunsOnTangentially new;
BRepLib::ExtendFace), after 5018, 6423 and 8494: whether a face runs on tangentially into a wall that
stays is told by the angle of the two faces' normals, and a face that grows within a closed spline has
a surface of its own. Before, a notch cut through the rounding round a whole slanting rim of a cylinder
or a cone was not removed, or left a body that is not valid.

Test: geometry/tests/port/p8496-notch-in-a-rounding-beside-a-curved-wall.cpp (geometry.port.8496), OCCT
alone. test_notch_in_a_ring_beside_a_cylinder is the reported body: the notch away from the line where the
rounding closes, the last weights off by 1e-14. test_notch_in_a_ring_beside_a_cone is the second
geometry, with equal weights, which needs the surface of its own. The other two tests there are of the
[second patch](8496-draft-past-the-line-where-a-rounding-closes.md). The before/after proof
(`tools/occt-port-proof.py 8496-bopalgo-rounding-tangent-to-a-curved-wall-not-grown-over-it`) is still to run.

## Measured

A trial (31.12.2026) on the kernel of kernel-check, K55, which has neither 8494 nor these patches:
BRepLib::ExtendFace and BRepLib::ContinuityOfFaces were led to copies with 8494's change and this one's.
**The patch itself has not run in the kernel yet.** Volumes in mm3, "without" is with 8494 alone. All
eight are valid with the patch.

| Body, notch, weights | Without | With | Exact |
|---|---|---|---|
| cylinder, across the closing line, equal | not removed | 24032.416406 | 24032.416411 |
| the same, off | not removed | 24032.416406 | 24032.416411 |
| cylinder, on the other side, equal | 24032.416411, valid | 24032.416411 | 24032.416411 |
| the same, off | 24032.416498, not valid, a tolerance of 8.4 | 24032.416411 | 24032.416411 |
| cone, across the closing line, equal | not removed | 28177.804117 | 28177.804117 |
| the same, off | 28177.629, valid | 28177.804117 | 28177.804117 |
| cone, on the other side, equal | not removed | 28177.804117 | 28177.804117 |
| the same, off | not removed | 28177.804117 | 28177.804117 |

The largest tolerance with it is 0.0002 mm. A removal took 3 to 5 s, before 4 to 14 s. The last three
rows' "without" is from [8494](../opencascade-patch-tests.md#8494).

The cause of the C0: along the edge between the rounding and its wall the normals are 3.8e-6 rad apart at
the most on the cylinder and 7.1e-6 on the cone, and the faces 7.4e-6 mm. The derivatives that
BRepLib::ContinuityOfFaces compares, square to the edge's curve in (u, v), are 1.7 to 2 rad apart at most places instead of pi. On
the flat top (u, v) are lengths, and there it gives G1.

With the normals alone and no surface of its own, both notches on the other side with equal weights were
not removed.

The older port tests that take features away or draft passed with the trial's code of both patches: 0432,
2715, 2968, 2971, 3080, 3115, 3171, 3576, 3597, 3755, 3818, 3843, 4457, 4479, 4499, 4956, 4974, 5018,
5266, 5275, 6070, 6132, 6156, 6423, 6436, 7668 and 8494. OCCT's own groups have not been run with it.

## What stays

Where the notch lies on the other side the rounding stays two faces, as the notch had left it: their
common edge lies across it beside where the notch was, and one more in the closing line.

BRepLib::ContinuityOfFaces is as it was, and still gives C0 for such an edge to its other callers:
BRepLib::EncodeRegularity, ShapeUpgrade_UnifySameDomain and the draft.
