# SPDX-License-Identifier: MIT
# The reporter's guitar headstock of MitCad Cloud report 2594 (mitcad#7298),
# found by its content id in cloud-2594/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (headstock-profile-reported-test.py): the outline of lines,
# arcs and splines tangent to each other is one region with its six holes
# beside the neck's, nothing is open, and Extrude takes it (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.headstock_profile_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/headstock-profile-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/headstock-profile-reported")
  set_tests_properties(cli.headstock_profile_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "headstock profile reported: skipped")
endif()
