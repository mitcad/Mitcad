# SPDX-License-Identifier: MIT
# Print Appearance's Threads on the copies of a threaded boss and hole, on
# the real kernel (mitcad#6746; print-repeated-threads-test.py): a boss with a
# modelled thread and a hole with a cosmetic one with an end chamfer and an
# undercut, each patterned with its thread and once more without it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.print_repeated_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/print-repeated-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/print-repeated-threads")
  set_tests_properties(cli.print_repeated_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
