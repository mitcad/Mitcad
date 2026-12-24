# SPDX-License-Identifier: MIT
# Move Parting Line (mitcad#5972, MitCad Cloud report #2298) with the real
# kernel: tests/draft_move_parting_line.json drafts an 88 x 88 x 12 mm
# block's sides 3 degrees about XZ, Symmetric without the option (as
# before) and with it, Two Sides (a step face in the plane) and One Side,
# refuses it with fixed edges, and saves the Symmetric one;
# tests/draft_move_parting_line_reopen.json opens it, recomputes it and edits
# its angle with the option kept. The geometry is geometry.draft_move_parting_line.
set(mitcad_draft_move_parting_line "${CMAKE_CURRENT_BINARY_DIR}/draft_move_parting_line")
file(MAKE_DIRECTORY "${mitcad_draft_move_parting_line}")
add_test(NAME cli.draft_move_parting_line
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/draft_move_parting_line.json"
          --save "${mitcad_draft_move_parting_line}/draft_move_parting_line.mitcad")
set_tests_properties(cli.draft_move_parting_line PROPERTIES
  WORKING_DIRECTORY "${mitcad_draft_move_parting_line}"
  FIXTURES_SETUP cli_draft_move_parting_line TIMEOUT 300)
add_test(NAME cli.draft_move_parting_line_reopen
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/draft_move_parting_line_reopen.json"
          --open "${mitcad_draft_move_parting_line}/draft_move_parting_line.mitcad")
set_tests_properties(cli.draft_move_parting_line_reopen PROPERTIES
  WORKING_DIRECTORY "${mitcad_draft_move_parting_line}"
  FIXTURES_REQUIRED cli_draft_move_parting_line TIMEOUT 300)
if(WIN32)
  foreach(mitcad_move_parting_test draft_move_parting_line draft_move_parting_line_reopen)
    set_property(TEST cli.${mitcad_move_parting_test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endforeach()
endif()

# The reporter's design, found by its content id in cloud-2298/ under
# MITCAD_MITCAD_REPORTED (draft-move-parting-line-reported-test.py): a plain
# square plate drafted Symmetric 3 degrees about XZ with Move Parting Line
# is the plate of the reporter's hand-drawn Sketch1; saved, reopened and
# edited to Two Sides it keeps the option (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.draft_move_parting_line_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/draft-move-parting-line-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/draft-move-parting-line-reported")
  set_tests_properties(cli.draft_move_parting_line_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "draft move parting line reported: skipped")
  if(WIN32)
    set_property(TEST cli.draft_move_parting_line_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
