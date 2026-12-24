# SPDX-License-Identifier: MIT
# Arcs of a cut Contour Roll opened with the Fixed Face past them
# (mitcad#6200, GitHub #1793): the picked run stays in place by the body's
# box, the first run and its hole move, and each Refold gives the cut roll's
# own body back where it was.
add_test(NAME cli.sheet_contour_roll_arcs_fixed
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_roll_arcs_fixed.json")
