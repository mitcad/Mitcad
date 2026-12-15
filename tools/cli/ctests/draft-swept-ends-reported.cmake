# SPDX-License-Identifier: MIT
# Draft of the flat ends of a swept body (mitcad#4642, follow-up of
# mitcad#4499) on the reporter's design of MitCad Cloud report #1746, found
# by its content id in cloud-1746/ under MITCAD_MITCAD_REPORTED, with the real
# kernel (draft-swept-ends-reported-test.py): each end alone and both,
# 15 degrees about the XY plane, One Side, Tangent Chain on, with and without
# Flip Pull Direction, builds one valid body; the two ends alone, mirror
# images, change its volume alike (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.draft_swept_ends_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/draft-swept-ends-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/draft-swept-ends-reported")
  set_tests_properties(cli.draft_swept_ends_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "draft swept ends reported: skipped")
endif()
