# SPDX-License-Identifier: MIT
# The two face drafts of the side milling cutter of MitCad Cloud report #2401
# (mitcad#6375), imported from the reporter's `.ipt` with its design history
# by the real kernel (ipt-face-drafts-reported-test.py): one about a fixed
# plane, one about a fixed edge, each on one of the two parts of a wall that
# have one name. Both come in as editable drafts (skipped without the part).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.ipt_face_drafts_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ipt-face-drafts-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/ipt-face-drafts-reported")
  set_tests_properties(cli.ipt_face_drafts_reported PROPERTIES TIMEOUT 1500
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "ipt face drafts reported: skipped")
endif()
