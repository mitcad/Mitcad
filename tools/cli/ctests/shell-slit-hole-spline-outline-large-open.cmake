# SPDX-License-Identifier: MIT
# Shell (mitcad#4422): the outline 2400 mm across with the slit hole, top removed (the stress corpus' item S1337): the fill check measured again with the fuzzy value of the body's size
# (tests/shell_slit_hole_spline_outline_large_open.json).
add_test(NAME cli.shell_slit_hole_spline_outline_large_open
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_slit_hole_spline_outline_large_open.json")
set_tests_properties(cli.shell_slit_hole_spline_outline_large_open PROPERTIES TIMEOUT 300)
