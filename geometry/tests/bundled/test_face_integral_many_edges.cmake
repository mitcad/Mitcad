# SPDX-License-Identifier: MIT
# The integral of a face with thousands of boundary curves (mitcad#6127):
# the curve that follows each one is found by the vertex they share, counted
# (IntegralCost::next_curves), with the exact area, also where a gap at a
# vertex two outlines share is bridged.
target_sources(test_geometry_booleans PRIVATE tests/test_face_integral_many_edges.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.face_integral_many_edges COMMAND test_geometry_booleans face_integral_many_edges)
set_tests_properties(geometry.face_integral_many_edges PROPERTIES TIMEOUT 300)
