# SPDX-License-Identifier: MIT
# A chamfer of 31 edges at once whose contact touches a far edge in a point,
# on a case of MITCAD_GEOMETRY_CASES written by the import's failure dump
# (mitcad#2599).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_far_edge_touch_case.cpp)
add_test(NAME geometry.chamfer_far_edge_touch_case COMMAND test_geometry_chamfer chamfer_far_edge_touch_case)
set_tests_properties(geometry.chamfer_far_edge_touch_case PROPERTIES TIMEOUT 600)
