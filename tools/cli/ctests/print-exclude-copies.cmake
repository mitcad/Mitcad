# SPDX-License-Identifier: MIT
# Print Appearance's Fillets and Chamfers on the copies of a boss, and its
# Threads on the crests of a modelled thread, on the real kernel (mitcad#6749;
# print-exclude-copies-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.print_exclude_copies
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/print-exclude-copies-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/print-exclude-copies")
  set_tests_properties(cli.print_exclude_copies PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
