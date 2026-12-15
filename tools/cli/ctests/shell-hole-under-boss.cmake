# SPDX-License-Identifier: MIT
# Shell (mitcad#4820): a pattern's last hole running under one of two small
# cylinders on a cylinder's top, a ball's flat top and a half torus's flat
# face (the stress corpus' items S5669, S4208 and S9641): the cavity leaves
# the cylinders solid, fills the hole with the others and builds the wall
# (tests/shell_hole_under_boss_*.json).
add_test(NAME cli.shell_hole_under_boss_cylinder
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_hole_under_boss_cylinder.json")
set_tests_properties(cli.shell_hole_under_boss_cylinder PROPERTIES TIMEOUT 300)
add_test(NAME cli.shell_hole_under_boss_ball
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_hole_under_boss_ball.json")
set_tests_properties(cli.shell_hole_under_boss_ball PROPERTIES TIMEOUT 300)
add_test(NAME cli.shell_hole_under_boss_half_torus
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_hole_under_boss_half_torus.json")
set_tests_properties(cli.shell_hole_under_boss_half_torus PROPERTIES TIMEOUT 300)
