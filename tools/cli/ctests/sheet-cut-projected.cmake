# SPDX-License-Identifier: MIT
# Sheet Cut Type Projected (mitcad#6262, GitHub #1885), with the real kernel:
# - tests/sheet_cut_projected.json: a slot projected onto the front, the
#   middle and the back of a sheet, across a bend of 90 degrees; its volume
#   and centre, the Flat Pattern's cutout for K 0.42, K 0.3 and a bend table,
#   Unfold and Refold; tests/sheet_cut_projected_reopen.json opens the saved
#   design again.
# - tests/sheet_cut_projected_bends.json: two profiles across two bends and
#   three flat faces, the two legs cut from one sketch by the extent, the
#   cut mirrored, a sweep that meets nothing.
# - tests/sheet_cut_projected_beside.json: beside a flange parallel to the
#   projection (an edge on its surface refused, a slot past it), a sketch in
#   the middle of the thickness, a profile beside the sheet.
set(mitcad_sheet_cut_projected "${CMAKE_CURRENT_BINARY_DIR}/sheet_cut_projected")
file(MAKE_DIRECTORY "${mitcad_sheet_cut_projected}")
add_test(NAME cli.sheet_cut_projected
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_projected.json"
          --save "${mitcad_sheet_cut_projected}/sheet_cut_projected.mitcad")
set_tests_properties(cli.sheet_cut_projected PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_projected}"
  FIXTURES_SETUP cli_sheet_cut_projected)
add_test(NAME cli.sheet_cut_projected_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_projected_reopen.json"
          --open "${mitcad_sheet_cut_projected}/sheet_cut_projected.mitcad")
set_tests_properties(cli.sheet_cut_projected_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_sheet_cut_projected}"
  FIXTURES_REQUIRED cli_sheet_cut_projected)
foreach(mitcad_projected bends beside)
  add_test(NAME cli.sheet_cut_projected_${mitcad_projected}
    COMMAND mitcad-cli run
            "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_cut_projected_${mitcad_projected}.json")
  set_tests_properties(cli.sheet_cut_projected_${mitcad_projected} PROPERTIES
    WORKING_DIRECTORY "${mitcad_sheet_cut_projected}")
endforeach()
# The reporter's design, found by its content id in github-1885/ under
# MITCAD_MITCAD_REPORTED (sheet-cut-projected-reported-test.py): one
# projected cut in place of each Extrude, Intersect and Sheet Cut chain
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_cut_projected_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-cut-projected-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-cut-projected-reported")
  set_tests_properties(cli.sheet_cut_projected_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet cut projected reported: skipped")
endif()
