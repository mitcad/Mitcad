# SPDX-License-Identifier: MIT
# Lofts along rails whose sections share two points with different edges
# between them (mitcad#7072): the side between the points runs through an
# inner section with one tangent plane, where the points are let go too.
# In the booleans bundle, as geometry.loft_rail_part_shared_edge.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_rail_held_side.cpp)
add_test(NAME geometry.loft_rail_held_side COMMAND test_geometry_booleans loft_rail_held_side)
set_tests_properties(geometry.loft_rail_held_side PROPERTIES TIMEOUT 300)
