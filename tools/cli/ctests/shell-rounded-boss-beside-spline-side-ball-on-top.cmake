# SPDX-License-Identifier: MIT
# Rounded shell of a spline block with a boss thinner than twice the wall
# beside its side and a ball on top (mitcad#4918, stress item of
# mitcad#4487), with the real kernel: one valid body of the exact cavity
# (tests/shell_rounded_boss_beside_spline_side_ball_on_top.json).
add_test(NAME cli.shell_rounded_boss_beside_spline_side_ball_on_top
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_rounded_boss_beside_spline_side_ball_on_top.json")
set_tests_properties(cli.shell_rounded_boss_beside_spline_side_ball_on_top PROPERTIES TIMEOUT 300)
