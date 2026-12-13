# SPDX-License-Identifier: MIT
# GitHub mitcad/Mitcad#1512 (mitcad#4417), the reporter's shape rebuilt: a
# cylinder drafted 10 degrees, cut flat through its side's seam from the top
# down to a step; Chamfer 1 of the edge between the top and the cut face,
# with the draft and with it suppressed: ok, one valid solid of the exact
# volume each (tests/chamfer_drafted_cylinder_cut_along_seam.json).
add_test(NAME cli.chamfer_drafted_cylinder_cut_along_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/chamfer_drafted_cylinder_cut_along_seam.json")
set_tests_properties(cli.chamfer_drafted_cylinder_cut_along_seam PROPERTIES TIMEOUT 300)
