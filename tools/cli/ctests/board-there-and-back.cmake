# SPDX-License-Identifier: MIT
# One board through Kerf Cuts, Bend Board, a hole made bent, and the switch
# to flat and back (mitcad#6988), with volumes and boxes worked out by hand:
# the hole is in both shapes, FlattenBoard1 comes and goes with the switch,
# and a switch that wood across the bend rules out is refused and changes
# nothing. (The many shapes of boards are cli.bend_board's and
# cli.flatten_board's.)
add_test(NAME cli.board_there_and_back
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/board_there_and_back.json")
set_tests_properties(cli.board_there_and_back PROPERTIES TIMEOUT 100)
