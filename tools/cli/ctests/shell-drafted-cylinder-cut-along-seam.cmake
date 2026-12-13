# SPDX-License-Identifier: MIT
# GitHub mitcad/Mitcad#1512 (mitcad#4417), the reporter's shape rebuilt: a
# cylinder drafted 10 degrees, cut flat through its side's seam from the top
# down to a step; Shell Inside 2 with the top removed and with the cut face
# removed, and the edge between the two chamfered with 1, with the draft and
# with it suppressed: ok, one valid solid of the exact volume each; then
# Shell 1 inside, Rounded, with the top removed, without the draft and with
# it: one valid solid of the geometry kernel's volume each
# (tests/shell_drafted_cylinder_cut_along_seam.json).
add_test(NAME cli.shell_drafted_cylinder_cut_along_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/shell_drafted_cylinder_cut_along_seam.json")
set_tests_properties(cli.shell_drafted_cylinder_cut_along_seam PROPERTIES TIMEOUT 300)
