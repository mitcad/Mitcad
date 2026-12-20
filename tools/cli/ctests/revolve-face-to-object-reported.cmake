# SPDX-License-Identifier: MIT
# Revolve of a body face up to an object on the reported design of MitCad
# Cloud report #2202 (mitcad#5751), in cloud-2202/ under
# MITCAD_MITCAD_REPORTED (revolve-face-to-object-reported-test.py): the
# split tube's lower face turned up to the turned upper piece's facing end,
# Join, previews and commits one valid hollow bend of the angle control's
# volume, follows Move1's angle from 37 to 30 degrees, and keeps it after
# save, reopen and an edit (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.revolve_face_to_object_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/revolve-face-to-object-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/revolve-face-to-object-reported")
  set_tests_properties(cli.revolve_face_to_object_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "revolve face to object reported: skipped")
endif()
