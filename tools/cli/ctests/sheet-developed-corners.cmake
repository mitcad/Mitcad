# SPDX-License-Identifier: MIT
# Corner Round and Corner Chamfer on a press brake lofted flange's and a
# contour roll's free corners (mitcad#5792, GitHub #1720): each trimmed
# through the thickness square to its facet or flat region, the blank
# following it.
add_test(NAME cli.sheet_developed_corners
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_developed_corners.json")
