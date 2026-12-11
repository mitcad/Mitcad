# SPDX-License-Identifier: MIT
# A surface loft from a chain of curves to a point (mitcad#4290): an open
# half circle, a whole circle and a 3D polyline each lofted to a point,
# first or last, free, ruled, Point Sharp and Point Tangent: one valid sheet
# that ends in the point, faces named after the curves, a cone's area where
# the apex lies above the circles' centre; a point in the middle and a
# closed loft with a point refused.
target_sources(test_geometry_surfaces PRIVATE tests/test_loft_point_chains.cpp)
add_test(NAME geometry.loft_point_chains COMMAND test_geometry_surfaces loft_point_chains)
set_tests_properties(geometry.loft_point_chains PROPERTIES TIMEOUT 300)
