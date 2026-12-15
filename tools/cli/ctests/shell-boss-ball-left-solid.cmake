# SPDX-License-Identifier: MIT
# Shell (mitcad#4550): a boss by the tip of a spline extrusion and a ball on its top (the stress corpus' item S8907): the cavity leaves the boss solid and the wall builds, with a warning that names the parts left solid
# (tests/shell_boss_ball_left_solid.json).
add_test(NAME cli.shell_boss_ball_left_solid
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_boss_ball_left_solid.json")
set_tests_properties(cli.shell_boss_ball_left_solid PROPERTIES TIMEOUT 300)
