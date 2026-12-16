# SPDX-License-Identifier: MIT
# A weighted tangent rounding whose rolling ball rolls off the narrow strip
# beside its closed edge onto the hole's wall (mitcad#5074): the rolling
# ball fillet's own ways, its closed blend re-cut with the conics, the
# volume exact.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_weighted_rolled_past.cpp)
add_test(NAME geometry.fillet_weighted_rolled_past COMMAND test_geometry_fillet_t_z fillet_weighted_rolled_past)
set_tests_properties(geometry.fillet_weighted_rolled_past PROPERTIES TIMEOUT 300)
