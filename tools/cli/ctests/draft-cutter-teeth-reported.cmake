# SPDX-License-Identifier: MIT
# The two face drafts of a side milling cutter (mitcad#6375) on the
# reporter's design of MitCad Cloud report #2401, found by its content id in
# cloud-2401/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (draft-cutter-teeth-reported-test.py): the inner wall of the 24 teeth
# drafted 45 degrees about the disc's face on each side, as the reporter's
# panel was set, each result one valid body with the file's cone; and the
# second draft on the body the file made it on, which gives the body the
# file stores after it (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.draft_cutter_teeth_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/draft-cutter-teeth-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/draft-cutter-teeth-reported")
  set_tests_properties(cli.draft_cutter_teeth_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "draft cutter teeth reported: skipped")
endif()
