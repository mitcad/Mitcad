# SPDX-License-Identifier: MIT
# Relief corner rounds at a reported design's sizes (mitcad#3509, follow-up
# of mitcad#3456), with the real kernel: tests/sheet_relief_corner_thick.json
# builds a 3 mm sheet with two flanges, the later one ending in a 25 x 15
# rectangular relief, and rounds the two corners at the back of that relief
# with an ordinary 3 mm Fillet; the body stays a sheet whose Flat Pattern,
# DXF, Unfold of that flange's bend and Refold keep both rounds, and saves the
# design, which tests/sheet_relief_corner_thick_reopen.json reopens (the Flat
# Pattern, the DXF and a new Unfold the same).
set(mitcad_sheet_relief_corner_thick "${CMAKE_CURRENT_BINARY_DIR}/sheet_relief_corner_thick")
file(MAKE_DIRECTORY "${mitcad_sheet_relief_corner_thick}")
add_test(NAME cli.sheet_relief_corner_thick
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_corner_thick.json"
          --save "${mitcad_sheet_relief_corner_thick}/sheet_relief_corner_thick.mitcad")
set_tests_properties(cli.sheet_relief_corner_thick PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_relief_corner_thick}"
  FIXTURES_SETUP cli_sheet_relief_corner_thick)
add_test(NAME cli.sheet_relief_corner_thick_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_corner_thick_reopen.json"
          --open "${mitcad_sheet_relief_corner_thick}/sheet_relief_corner_thick.mitcad")
set_tests_properties(cli.sheet_relief_corner_thick_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_relief_corner_thick}"
  FIXTURES_REQUIRED cli_sheet_relief_corner_thick)
if(WIN32)
  foreach(mitcad_relief_test sheet_relief_corner_thick sheet_relief_corner_thick_reopen)
    set_property(TEST cli.${mitcad_relief_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
