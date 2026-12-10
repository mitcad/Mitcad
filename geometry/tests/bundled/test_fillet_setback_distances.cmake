# SPDX-License-Identifier: MIT
# Setback distances per corner (mitcad#3952, GitHub mitcad/Mitcad#1364): a
# 40 x 30 x 20 box's corner listed with its own setback: twelve 3 mm
# roundings with setback corners trimmed 8 mm from it (the other corners at
# 4.5 mm), the same setback as worked out changing nothing, the refusals in
# words (too small, two ends of an edge, no distance, twice, no vertex);
# mixed radii; G2 corners curvature continuous at 8 mm; a chamfer's blend
# corner in the plane through the six ends of the cuts.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_setback_distances.cpp)
add_test(NAME geometry.fillet_setback_distances COMMAND test_geometry_fillet_o_s fillet_setback_distances)
set_tests_properties(geometry.fillet_setback_distances PROPERTIES TIMEOUT 300)
