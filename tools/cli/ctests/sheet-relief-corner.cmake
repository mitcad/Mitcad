# SPDX-License-Identifier: MIT
# An ordinary Fillet or Chamfer on the corners at the back of a flange's
# rectangular relief, away from the bend (mitcad#3456), with the real kernel:
# tests/sheet_relief_corner_fillet.json rounds both corners, the body stays a
# sheet whose Flat Pattern, DXF, bend table, drawing Flat Pattern view, nested
# cut sheet, Unfold and Refold have the rounds, and saves the design, which
# tests/sheet_relief_corner_fillet_reopen.json reopens (the Flat Pattern, the
# DXF and a new Unfold the same); tests/sheet_relief_corner_cases.json rounds
# and bevels one or both corners, refuses rounds and chamfers larger than the
# corners' sides in words, keeps the refusal of a fillet that also picks a
# surface edge, and runs Fold, Perforate and Bend on the rounded sheet.
set(mitcad_sheet_relief_corner "${CMAKE_CURRENT_BINARY_DIR}/sheet_relief_corner")
file(MAKE_DIRECTORY "${mitcad_sheet_relief_corner}")
add_test(NAME cli.sheet_relief_corner_fillet
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_corner_fillet.json"
          --save "${mitcad_sheet_relief_corner}/sheet_relief_corner_fillet.mitcad")
set_tests_properties(cli.sheet_relief_corner_fillet PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_relief_corner}"
  FIXTURES_SETUP cli_sheet_relief_corner_fillet)
add_test(NAME cli.sheet_relief_corner_fillet_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_corner_fillet_reopen.json"
          --open "${mitcad_sheet_relief_corner}/sheet_relief_corner_fillet.mitcad")
set_tests_properties(cli.sheet_relief_corner_fillet_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_relief_corner}"
  FIXTURES_REQUIRED cli_sheet_relief_corner_fillet)
add_test(NAME cli.sheet_relief_corner_cases
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_relief_corner_cases.json")
if(WIN32)
  foreach(mitcad_relief_test sheet_relief_corner_fillet sheet_relief_corner_fillet_reopen
          sheet_relief_corner_cases)
    set_property(TEST cli.${mitcad_relief_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()
