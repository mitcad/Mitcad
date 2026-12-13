# SPDX-License-Identifier: MIT
# GitHub mitcad/Mitcad#1512 (mitcad#4417), the reporter's shape rebuilt: a
# cylinder drafted 10 degrees, cut flat through its side's seam from the top
# down to a step; the edge between the top and the cut face rounded with
# Tangent Chain and Rolling Ball at 0.001, 1 and 3 mm, and with the draft
# suppressed at 0.001 and 1 mm: ok, one valid solid of the kernel's volume
# each (tests/fillet_drafted_cylinder_cut_along_seam.json).
add_test(NAME cli.fillet_drafted_cylinder_cut_along_seam
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet_drafted_cylinder_cut_along_seam.json")
set_tests_properties(cli.fillet_drafted_cylinder_cut_along_seam PROPERTIES TIMEOUT 300)
