# SPDX-License-Identifier: MIT
# Shell (mitcad#4422): the body below a split on a slit hole's floor, its top on two faces (the stress corpus' item S6479): the cavity of the body with its faces on one plane made one
# (tests/shell_split_on_hole_floor_spline_outline.json).
add_test(NAME cli.shell_split_on_hole_floor_spline_outline
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_split_on_hole_floor_spline_outline.json")
set_tests_properties(cli.shell_split_on_hole_floor_spline_outline PROPERTIES TIMEOUT 300)
