# SPDX-License-Identifier: MIT
# A chamfer of 31 edges at once on a design's base, six of them hole rims
# chamfered out to the foot of a notch about the hole (port patch 2714), on
# a case of MITCAD_GEOMETRY_CASES written by the import's failure dump
# (mitcad#2599, mitcad#2714).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_far_edge_touch_case.cpp)
add_test(NAME geometry.chamfer_far_edge_touch_case COMMAND test_geometry_chamfer chamfer_far_edge_touch_case)
set_tests_properties(geometry.chamfer_far_edge_touch_case PROPERTIES TIMEOUT 600)
