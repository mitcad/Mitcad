# SPDX-License-Identifier: MIT
# Perpendicular ends of lofts along a rail whose sections share two points
# with different edges between them (mitcad#7078): the side between the points
# leaves the section at right angles too.
# In the booleans bundle, as geometry.loft_rail_held_side.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_rail_held_perpendicular.cpp)
add_test(NAME geometry.loft_rail_held_perpendicular
         COMMAND test_geometry_booleans loft_rail_held_perpendicular)
set_tests_properties(geometry.loft_rail_held_perpendicular PROPERTIES TIMEOUT 300)
