# SPDX-License-Identifier: MIT
# A flange on a whole edge that runs on into a corner round (mitcad#3560),
# with the real kernel: the rules' bend relief cut beside the bend's end,
# outside the flange's span, where the round's material goes on past the
# edge's end, with the analytic volume and Flat Pattern area
# (tests/sheet_flange_relief_beside_round.json).
add_test(NAME cli.sheet_flange_relief_beside_round
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_relief_beside_round.json")
set_tests_properties(cli.sheet_flange_relief_beside_round PROPERTIES TIMEOUT 180)
