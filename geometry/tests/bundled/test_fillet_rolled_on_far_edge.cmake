# SPDX-License-Identifier: MIT
# A rounding wider than the narrow strip beside its edge, whose ball rolls
# on the strip's far edge where a knuckle or a wall rises square to the
# strip (mitcad#4196, a reported cover's rounding rebuilt from its
# numbers): one valid solid without a note, the rounding a cylinder about
# its exact centre line, the strip taken away, the volume exact.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_rolled_on_far_edge.cpp)
add_test(NAME geometry.fillet_rolled_on_far_edge COMMAND test_geometry_fillet_o_s fillet_rolled_on_far_edge)
set_tests_properties(geometry.fillet_rolled_on_far_edge PROPERTIES TIMEOUT 300)
