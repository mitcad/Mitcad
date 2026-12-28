# SPDX-License-Identifier: MIT
# Lips at Diagonal corners across a corner gap (mitcad#3560), with the real
# kernel: the reported tray, a Flange on four edges with Diagonal corners,
# and an outward lip flange on its four walls' top edges, the lips cut on
# the corners' bisecting planes and their bends ending, at each angle, where
# their cross-section clears the plane half the gap off it, with the
# analytic volume and Flat Pattern area
# (tests/sheet_flange_diagonal_lips.json).
add_test(NAME cli.sheet_flange_diagonal_lips
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_diagonal_lips.json")
set_tests_properties(cli.sheet_flange_diagonal_lips PROPERTIES TIMEOUT 180)
