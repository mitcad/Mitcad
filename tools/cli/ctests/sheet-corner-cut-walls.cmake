# SPDX-License-Identifier: MIT
# The thickness edges an edit of a Corner Round or a Corner Chamfer lists and
# highlights at walls an Extrude cut left in a sheet, with no sheet feature in
# between (mitcad#7835; sheet-corner-cut-walls-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_corner_cut_walls
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-corner-cut-walls-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-corner-cut-walls")
  set_tests_properties(cli.sheet_corner_cut_walls PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
