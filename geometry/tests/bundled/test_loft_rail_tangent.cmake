# SPDX-License-Identifier: MIT
# A loft's Tangent end along a rail (mitcad#2884): a block's top to a
# smaller square through one arc rail that leaves the top off the upright;
# the loft leaves the top tangent to the block's sides all along it, its
# corner follows the rail eased into the takeoff over the first third of
# the loft (as the `.f3d` files store it) and the rail exactly after that.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_rail_tangent.cpp)
add_test(NAME geometry.loft_rail_tangent COMMAND test_geometry_loft_shell loft_rail_tangent)
set_tests_properties(geometry.loft_rail_tangent PROPERTIES TIMEOUT 300)
