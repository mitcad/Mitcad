# SPDX-License-Identifier: MIT
# A flange beside a chamfered corner whose wall keeps the edge's width
# (`keep_width`, mitcad#6439), with the real kernel: the bend's end runs,
# straight in the flat pattern, from the face's corner at the setback line
# to the wall's corner; one corner and both, on one edge's route and the
# corner gap's, the wall's corners rounded after it, and the flange without
# it, with the analytic volumes and Flat Pattern areas
# (tests/sheet_flange_beside_chamfer.json).
add_test(NAME cli.sheet_flange_beside_chamfer
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_beside_chamfer.json")
set_tests_properties(cli.sheet_flange_beside_chamfer PROPERTIES TIMEOUT 180)
