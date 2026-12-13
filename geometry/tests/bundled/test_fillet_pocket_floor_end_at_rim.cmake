# SPDX-License-Identifier: MIT
# A pocket's floor edges rounded with 2 where the floor ends at the rim and
# the pocket's walls run on tangentially past it (port patch 4449,
# mitcad#4449): five edges at each end vertex, the rounding's end cut on
# the rim's plane alone; one valid solid, the volume added the rounding's
# own.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_pocket_floor_end_at_rim.cpp)
add_test(NAME geometry.fillet_pocket_floor_end_at_rim COMMAND test_geometry_fillet_o_s fillet_pocket_floor_end_at_rim)
set_tests_properties(geometry.fillet_pocket_floor_end_at_rim PROPERTIES TIMEOUT 600)
