# SPDX-License-Identifier: MIT
# A boss's foot rounded where an arm's side walls end tangentially at the
# boss, built past the narrow underside: the walls end where the arm ends, on
# both sides (mitcad#7517).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_foot_past_arm_end.cpp)
add_test(NAME geometry.fillet_foot_past_arm_end COMMAND test_geometry_fillet_f_n fillet_foot_past_arm_end)
set_tests_properties(geometry.fillet_foot_past_arm_end PROPERTIES TIMEOUT 120)
