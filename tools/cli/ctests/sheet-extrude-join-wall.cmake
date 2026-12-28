# SPDX-License-Identifier: MIT
# An Extrude Join in a flange wall's plane, drawn up to a 30-degree contour
# flange's outside surface, keeps the body sheet metal (mitcad#5114, cloud
# report #1965) with the real kernel: a Flange on the rest of the edge
# beside it and the Flat Pattern of the whole part build; a tapered Join
# keeps the taper's words and a Join across the contour flange's bend says
# that it runs into it at an angle, naming Corner Seam
# (tests/sheet_extrude_join_wall.json).
add_test(NAME cli.sheet_extrude_join_wall
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_extrude_join_wall.json")
set_tests_properties(cli.sheet_extrude_join_wall PROPERTIES TIMEOUT 300)
