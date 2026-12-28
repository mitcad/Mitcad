# SPDX-License-Identifier: MIT
# Hole callouts on a Table Pattern's copies, and the threads of copies scaled
# whole, on the real kernel (mitcad#6730; drawing-table-row-callout-test.py):
# each row's own diameter, depth and counterbore, rows of the same sizes
# counted together; a tapped hole's 10 mm of thread 5 mm long in its body's
# copy at 50 %, and 10 mm on a copy of the hole built again.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_table_row_callout
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-table-row-callout-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing-table-row-callout")
  set_tests_properties(cli.drawing_table_row_callout PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
