# SPDX-License-Identifier: MIT
# Contour Flange along a chain and a loop of edges with a section of two lines
# (mitcad#3380), with the real kernel: a 1 mm plate and a section up and then
# outwards along three of its edges and around all four, every wall and bend
# mitred at each corner, with analytic volumes, bounding boxes and Flat
# Pattern areas; one corner's own miter (the Corners list) changing that
# corner alone; a Corner Gap of 0 refused in words with the plate left as it
# was; the rules' corner relief at flange corners on the loop
# (tests/sheet_contour_flange_edges.json).
add_test(NAME cli.sheet_contour_flange_edges
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_contour_flange_edges.json")
set_tests_properties(cli.sheet_contour_flange_edges PROPERTIES TIMEOUT 180)
