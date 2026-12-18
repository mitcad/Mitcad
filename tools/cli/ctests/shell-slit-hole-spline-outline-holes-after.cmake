# SPDX-License-Identifier: MIT
# Shell (mitcad#5285): the outline 4 mm across with the slit hole, top removed, then patterned holes cut into the wall (the stress corpus' item S7396), its volume
# (tests/shell_slit_hole_spline_outline_holes_after.json).
add_test(NAME cli.shell_slit_hole_spline_outline_holes_after
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_slit_hole_spline_outline_holes_after.json")
set_tests_properties(cli.shell_slit_hole_spline_outline_holes_after PROPERTIES TIMEOUT 300)
