# SPDX-License-Identifier: MIT
# Shell (mitcad#4422): a pattern's holes nearer than twice the wall to a spline side, top removed (the stress corpus' item S7309): their thin walls go with their cuts
# (tests/shell_pattern_holes_near_spline_side.json).
add_test(NAME cli.shell_pattern_holes_near_spline_side
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_pattern_holes_near_spline_side.json")
set_tests_properties(cli.shell_pattern_holes_near_spline_side PROPERTIES TIMEOUT 300)
