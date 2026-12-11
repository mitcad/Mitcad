# SPDX-License-Identifier: MIT
# A tooth's tip rounded wider than both faces beside its edge, each ending in
# a point at one of the edge's ends: the rounding runs on past the edge's ends
# and the tooth's sides cut it (mitcad#4124).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_tooth_tip.cpp)
add_test(NAME geometry.fillet_tooth_tip COMMAND test_geometry_fillet_t_z fillet_tooth_tip)
set_tests_properties(geometry.fillet_tooth_tip PROPERTIES TIMEOUT 300)
