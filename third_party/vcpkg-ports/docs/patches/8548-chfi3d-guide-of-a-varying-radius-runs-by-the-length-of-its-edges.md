# 8548

[8548-chfi3d-guide-of-a-varying-radius-runs-by-the-length-of-its-edges.patch](../../opencascade/8548-chfi3d-guide-of-a-varying-radius-runs-by-the-length-of-its-edges.patch)

W-548, the whole face of mitcad#8064's report (ChFi3d_GuideByLength, new, and ChFi3d_PerformElSpine in
ChFi3d_Builder_0.cxx), after 5263: the guide of a rounding whose radius changes along several edges runs by
their length, as the abscissas do that the radii are given at. Before, a radius given at the vertex between two
edges stood elsewhere where the edges' curves run unevenly.

Test: geometry/tests/port/p8548-radius-at-a-vertex-between-unevenly-run-edges.cpp (geometry.port.8548), OCCT
alone. test_radius_at_the_tail_of_a_wing is the reported shape as an extrusion: both long edges in one contour,
0.95 at the fronts and 0.01 at the tail. test_radius_at_the_middle_of_an_arch is a wide arch of two edges, 2 at
its ends and 4 or 1 at the middle. Each outline is made of the same two parabolas run at different speeds; every
result is valid and takes what the one on edges run by their length takes.
The before/after proof (`tools/occt-port-proof.py 8548-chfi3d-guide-of-a-varying-radius-runs-by-the-length-of-its-edges`) is still to run.
