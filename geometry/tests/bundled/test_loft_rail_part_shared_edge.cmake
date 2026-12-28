# SPDX-License-Identifier: MIT
# Lofts along rails through three sections of which only two neighbours share
# an edge (mitcad#7066): one closed valid solid, clean in Check Geometry, the
# side along the shared edge starting at the second section, the volumes
# worked out by hand; sections that share nothing, and those that all share
# the edge, keep their one side per edge. In the booleans bundle, as
# geometry.loft_rail_shared_edge.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_rail_part_shared_edge.cpp)
add_test(NAME geometry.loft_rail_part_shared_edge COMMAND test_geometry_booleans loft_rail_part_shared_edge)
set_tests_properties(geometry.loft_rail_part_shared_edge PROPERTIES TIMEOUT 300)
