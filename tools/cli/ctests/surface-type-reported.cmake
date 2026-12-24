# SPDX-License-Identifier: MIT
# Surface Type Analysis of a pipe along a line, a Blend Curve and a line on
# the reported design of MitCad Cloud report #2304 (mitcad#5960), in
# cloud-2304/ under MITCAD_MITCAD_REPORTED (surface-type-reported-test.py):
# the faces along the lines are cylindrical, the one along the blend a
# spline, the end caps planar (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.surface_type_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/surface-type-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/surface-type-reported")
  set_tests_properties(cli.surface_type_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "surface type reported: skipped")
endif()
