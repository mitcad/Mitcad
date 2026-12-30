# SPDX-License-Identifier: MIT
# A hole's rim projected into a sketch, in the design and from a linked
# plate, stays a circle with its dimension when a Sheet Cut before the sketch
# rebuilds the sheet with B-spline rims, and a sketch saved with the spline
# opens without a warning (mitcad#7442, project-sheet-rim-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.project_sheet_rim
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/project-sheet-rim-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/project-sheet-rim")
  set_tests_properties(cli.project_sheet_rim PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
