# SPDX-License-Identifier: MIT
# Wrap Body on the reporter's tile of MitCad Cloud report 1945 (mitcad#5024),
# found by the report zip's content id in cloud-1945/ under
# MITCAD_MITCAD_REPORTED, with the real kernel (wrap-body-reported-test.py):
# Body9 wrapped round an axis parallel to its flat back at the radius where
# six copies close a ring, its faces and names kept; Circular Pattern of it
# about the same axis, the copies meeting at the seams and joining into one
# solid ring of six panels' volume (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wrap_body_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wrap-body-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wrap-body-reported")
  set_tests_properties(cli.wrap_body_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "wrap body reported: skipped")
endif()
