# SPDX-License-Identifier: MIT
# Shell (mitcad#4820): a pattern's last hole running under one of two small
# cylinders on a cylinder's top (the stress corpus' item S5669): the cavity
# leaves the cylinders solid, fills the hole with the others and builds the
# wall (tests/shell_hole_under_boss_cylinder.json).
add_test(NAME cli.shell_hole_under_boss_cylinder
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_hole_under_boss_cylinder.json")
set_tests_properties(cli.shell_hole_under_boss_cylinder PROPERTIES TIMEOUT 300)
