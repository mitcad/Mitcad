# SPDX-License-Identifier: MIT
# A boss's foot rounded and chamfered across the ridge of a symmetric draft,
# the boss's seam at the ridge's end and away from it, with the port's patch
# 6953 (mitcad#6953).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_boss_foot_ridge.cpp)
add_test(NAME geometry.fillet_boss_foot_ridge COMMAND test_geometry_fillet_a_e fillet_boss_foot_ridge)
set_tests_properties(geometry.fillet_boss_foot_ridge PROPERTIES TIMEOUT 120)
