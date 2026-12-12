# SPDX-License-Identifier: MIT
# Shell of an extruded spline outline whose blind hole breaks through the
# side by a slit with knife edges (mitcad#4422, the stress corpus' item
# S0028): hollowed with no face removed, the cavity built from the body with
# its cuts filled (tests/shell_slit_hole_spline_outline.json).
add_test(NAME cli.shell_slit_hole_spline_outline
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_slit_hole_spline_outline.json")
set_tests_properties(cli.shell_slit_hole_spline_outline PROPERTIES TIMEOUT 300)
