# SPDX-License-Identifier: MIT
# A Flange and a Contour Flange on edges that go on from each other in a line
# (mitcad#5746), with the real kernel: a Face joined in a panel's plane leaves
# one panel (no seam) whose straight side is two edges; one Flange on both is
# one bend and one wall along the whole side (its analytic volume and Flat
# Pattern area, no corner and no recorded gap between them), with a real
# corner at the side's end still mitred with its corner gap and equal to the
# same Flange on a plain face; the Contour Flange's body equal to the same one
# on a plain face's side (tests/sheet_flange_edges_line.json).
add_test(NAME cli.sheet_flange_edges_line
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_edges_line.json")
set_tests_properties(cli.sheet_flange_edges_line PROPERTIES TIMEOUT 180)
