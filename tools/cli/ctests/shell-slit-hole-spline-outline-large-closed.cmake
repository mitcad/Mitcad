# SPDX-License-Identifier: MIT
# Shell (mitcad#4422): the outline 2400 mm across with the slit hole and a centre hole, closed void (the stress corpus' item S6957): both holes filled together
# (tests/shell_slit_hole_spline_outline_large_closed.json).
add_test(NAME cli.shell_slit_hole_spline_outline_large_closed
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_slit_hole_spline_outline_large_closed.json")
set_tests_properties(cli.shell_slit_hole_spline_outline_large_closed PROPERTIES TIMEOUT 300)
