# SPDX-License-Identifier: MIT
# Corner Seam with Extend Corner between a flange wall's end and a
# 30-degree contour flange's end (mitcad#5177, the reply to the report of
# mitcad#5114) with the real kernel (tests/sheet_corner_seam_sloped_wall.json):
# the flange's wall runs on square to the corner's line, down to the
# contour flange's outside surface, which is not the shape the report's
# Join gives; the gap is a corner gap of the sheet and the Flat Pattern is
# valid.
add_test(NAME cli.sheet_corner_seam_sloped_wall
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_corner_seam_sloped_wall.json")
set_tests_properties(cli.sheet_corner_seam_sloped_wall PROPERTIES TIMEOUT 300)
