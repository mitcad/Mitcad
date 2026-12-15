# SPDX-License-Identifier: MIT
# Straight sheet cuts through all on both sides (mitcad#4697, GitHub #1628),
# with the real kernel: tests/sheet_cut_straight_symmetric.json builds a
# U-channel whose walls differ in height and cuts circles sketched between
# the walls (off the middle and in it) with the extent Symmetric: each cut
# takes a hole from both walls, previewed and added alike; a rectangular
# pattern (copies cut at once), a pattern of one copy and a mirror repeat
# both holes; All stays one-sided, Flip choosing the wall; the Flat Pattern
# holds every hole. tests/sheet_cut_straight_symmetric_reopen.json opens
# the saved design again: the extent and every volume as before.
set(mitcad_sheet_cut_symmetric "${CMAKE_CURRENT_BINARY_DIR}/sheet_cut_straight_symmetric")
file(MAKE_DIRECTORY "${mitcad_sheet_cut_symmetric}")
add_test(NAME cli.sheet_cut_straight_symmetric
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_straight_symmetric.json"
          --save "${mitcad_sheet_cut_symmetric}/sheet_cut_straight_symmetric.mitcad")
set_tests_properties(cli.sheet_cut_straight_symmetric PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_symmetric}"
  FIXTURES_SETUP cli_sheet_cut_straight_symmetric)
add_test(NAME cli.sheet_cut_straight_symmetric_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_straight_symmetric_reopen.json"
          --open "${mitcad_sheet_cut_symmetric}/sheet_cut_straight_symmetric.mitcad")
set_tests_properties(cli.sheet_cut_straight_symmetric_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_symmetric}"
  FIXTURES_REQUIRED cli_sheet_cut_straight_symmetric)
