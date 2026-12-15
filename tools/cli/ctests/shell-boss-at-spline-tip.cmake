# SPDX-License-Identifier: MIT
# Shell (mitcad#4820): a boss by the tip of a spline extrusion and two square
# bosses on its top (the stress corpus' item S4140): the cavity leaves the
# bosses solid and builds the rest, with the warning that the wall does not
# fit under them (tests/shell_boss_at_spline_tip.json).
add_test(NAME cli.shell_boss_at_spline_tip
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_boss_at_spline_tip.json")
set_tests_properties(cli.shell_boss_at_spline_tip PROPERTIES TIMEOUT 300)
