# SPDX-License-Identifier: MIT
# Shell (mitcad#5285): the outline 4 mm across with the slit hole and a ring groove turned into the top, hollowed with no face removed (the stress corpus' item S0268), its volume
# (tests/shell_slit_hole_spline_outline_groove.json).
add_test(NAME cli.shell_slit_hole_spline_outline_groove
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_slit_hole_spline_outline_groove.json")
set_tests_properties(cli.shell_slit_hole_spline_outline_groove PROPERTIES TIMEOUT 300)
