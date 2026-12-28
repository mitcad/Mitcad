# SPDX-License-Identifier: MIT
# The integrals of a B-spline face of many spans inside a curve of many
# pieces (mitcad#7336): the same as with few knots, at a fraction of the
# surface points, counted (IntegralCost::evaluations); a span the nodes do
# not resolve is integrated at every boundary point. And that the integral
# is kept for the same face (no surface point the second time) and made anew
# for one changed in place.
target_sources(test_geometry_booleans PRIVATE tests/test_face_integral_many_spans.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.face_integral_many_spans COMMAND test_geometry_booleans face_integral_many_spans)
set_tests_properties(geometry.face_integral_many_spans PROPERTIES TIMEOUT 60)
