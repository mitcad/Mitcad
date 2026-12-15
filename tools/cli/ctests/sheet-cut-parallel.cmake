# SPDX-License-Identifier: MIT
# Sheet Cut Type Profiles from a sketch parallel to its face, on one face or
# two (mitcad#4772, GitHub #1634), with the real kernel:
# tests/sheet_cut_parallel.json builds a U-channel and cuts rectangles that
# cross a wall's tangent line into its bend, sketched between the walls (in
# the middle and off it), on a wall's outer face and outside the channel:
# on one wall each cut takes what the same rectangle sketched on the wall's
# face takes, on both walls twice that, previewed and added alike; a mirror
# repeats a cut on both walls, the Flat Pattern holds every cutout, moving
# the sketch's plane keeps the cuts, and a sketch square to the walls is
# refused in words. tests/sheet_cut_parallel_reopen.json opens the saved
# design again: the faces and every volume as before.
set(mitcad_sheet_cut_parallel "${CMAKE_CURRENT_BINARY_DIR}/sheet_cut_parallel")
file(MAKE_DIRECTORY "${mitcad_sheet_cut_parallel}")
add_test(NAME cli.sheet_cut_parallel
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_parallel.json"
          --save "${mitcad_sheet_cut_parallel}/sheet_cut_parallel.mitcad")
set_tests_properties(cli.sheet_cut_parallel PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_parallel}"
  FIXTURES_SETUP cli_sheet_cut_parallel)
add_test(NAME cli.sheet_cut_parallel_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_parallel_reopen.json"
          --open "${mitcad_sheet_cut_parallel}/sheet_cut_parallel.mitcad")
set_tests_properties(cli.sheet_cut_parallel_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_parallel}"
  FIXTURES_REQUIRED cli_sheet_cut_parallel)
