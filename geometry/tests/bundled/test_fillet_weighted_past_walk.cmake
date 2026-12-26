# SPDX-License-Identifier: MIT
# A conic fillet of a curved edge, its blend open at both ends of its walk
# (mitcad#6812): the rails past the start and past the end lie equally near
# the rolling ball's contacts, the one the mirror image of the other. On a rim
# between two notches and a valley of tubes they leave the walk where its
# contacts end, not at the tip of its straight end piece (mitcad#6842).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_weighted_past_walk.cpp)
add_test(NAME geometry.fillet_weighted_past_walk COMMAND test_geometry_fillet_t_z fillet_weighted_past_walk)
set_tests_properties(geometry.fillet_weighted_past_walk PROPERTIES TIMEOUT 300)
