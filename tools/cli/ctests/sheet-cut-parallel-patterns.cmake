# SPDX-License-Identifier: MIT
# Patterns and mirrors of Sheet Cuts from a sketch parallel to their face
# that cross the bends (mitcad#4914, follow-up of mitcad#4772), with the real
# kernel: tests/sheet_cut_parallel_patterns.json builds a U-channel and cuts a
# rectangle sketched on its mid-plane across a flange's bend, on one flange
# and on both; a rectangular pattern along the bends and a mirror about a
# plane across them repeat each cut, and a mirror about the mid-plane carries
# the one-flange cut onto the other flange: every copy takes what the
# original took, the sheet stays valid, and the Flat Pattern holds every
# cutout at its developed size. tests/sheet_cut_parallel_patterns_reopen.json
# opens the saved design again: every volume and the Flat Pattern as before.
set(mitcad_sheet_cut_parallel_patterns "${CMAKE_CURRENT_BINARY_DIR}/sheet_cut_parallel_patterns")
file(MAKE_DIRECTORY "${mitcad_sheet_cut_parallel_patterns}")
add_test(NAME cli.sheet_cut_parallel_patterns
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_parallel_patterns.json"
          --save "${mitcad_sheet_cut_parallel_patterns}/sheet_cut_parallel_patterns.mitcad")
set_tests_properties(cli.sheet_cut_parallel_patterns PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_parallel_patterns}"
  FIXTURES_SETUP cli_sheet_cut_parallel_patterns)
add_test(NAME cli.sheet_cut_parallel_patterns_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_parallel_patterns_reopen.json"
          --open "${mitcad_sheet_cut_parallel_patterns}/sheet_cut_parallel_patterns.mitcad")
set_tests_properties(cli.sheet_cut_parallel_patterns_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_parallel_patterns}"
  FIXTURES_REQUIRED cli_sheet_cut_parallel_patterns)
