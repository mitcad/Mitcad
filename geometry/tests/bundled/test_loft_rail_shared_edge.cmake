# SPDX-License-Identifier: MIT
# Lofts along one rail between sections turned about an edge or a point they
# share (mitcad#7061, a reported wingtip: an airfoil and a tip profile at
# right angles on its trailing edge): one closed valid solid, clean in Check
# Geometry, no side face along the shared edge, the rail on it; so with
# rectangles (free and Perpendicular) and circles of a known volume, and a
# surface loft of lines. In the booleans bundle, the loft_shell bundle being
# full.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_rail_shared_edge.cpp)
add_test(NAME geometry.loft_rail_shared_edge COMMAND test_geometry_booleans loft_rail_shared_edge)
set_tests_properties(geometry.loft_rail_shared_edge PROPERTIES TIMEOUT 300)
