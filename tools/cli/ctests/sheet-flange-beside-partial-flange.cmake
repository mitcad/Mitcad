# SPDX-License-Identifier: MIT
# A Flange on each free stretch of an edge beside a Contour Flange that
# covers only part of it (mitcad#3726), with the real kernel: each named by
# its point on the panel's chart, a reference by piece number alone and a
# point where the contour flange is refused in words, the Flat Pattern
# with all four bends, the contour flange's offsets edited, and saved and
# opened again (tests/sheet_flange_beside_partial_flange*.json).
set(flange_beside_partial_file "${CMAKE_CURRENT_BINARY_DIR}/sheet_flange_beside_partial_flange.mitcad")
add_test(NAME cli.sheet_flange_beside_partial_flange
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_beside_partial_flange.json"
          --save "${flange_beside_partial_file}")
set_tests_properties(cli.sheet_flange_beside_partial_flange PROPERTIES
  TIMEOUT 180 FIXTURES_SETUP cli_sheet_flange_beside_partial_flange)
add_test(NAME cli.sheet_flange_beside_partial_flange_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_flange_beside_partial_flange_reopen.json"
          --open "${flange_beside_partial_file}")
set_tests_properties(cli.sheet_flange_beside_partial_flange_reopen PROPERTIES
  FIXTURES_REQUIRED cli_sheet_flange_beside_partial_flange)
