# SPDX-License-Identifier: MIT
# The narrow-face check of a fillet with the reach at each place of an edge
# (mitcad#5447): a face is named only where its far edge lies within the
# reach at its place of the edge, never more than the contact given, and
# that place is painted where the reach changes along the edge.
target_sources(test_geometry_chamfer PRIVATE tests/test_narrow_reach_by_place.cpp)
add_test(NAME geometry.narrow_reach_by_place COMMAND test_geometry_chamfer narrow_reach_by_place)
set_tests_properties(geometry.narrow_reach_by_place PROPERTIES TIMEOUT 120)
