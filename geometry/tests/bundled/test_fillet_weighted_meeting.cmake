# SPDX-License-Identifier: MIT
# Weighted tangent roundings that meet one another past a consumed tip
# (mitcad#4894): port patch 4821's frame corner, its three edges between two
# tubes rounded 2 at weight 2, re-cut from the rolling ball's blends.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_weighted_meeting.cpp)
add_test(NAME geometry.fillet_weighted_meeting COMMAND test_geometry_fillet_t_z fillet_weighted_meeting)
set_tests_properties(geometry.fillet_weighted_meeting PROPERTIES TIMEOUT 300)
