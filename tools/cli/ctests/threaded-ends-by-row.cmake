# SPDX-License-Identifier: MIT
# Threaded ends whose thread, usable length, shoulder or rim and gap come
# from the rows of their parts' tables (mitcad#6756,
# threaded-ends-by-row-test.py): read by row, joined at the row's gap, also
# after a change of size, and no interference at that depth.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.threaded_ends_by_row
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/threaded-ends-by-row-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/threaded-ends-by-row")
  set_tests_properties(cli.threaded_ends_by_row PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
