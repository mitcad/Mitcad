# SPDX-License-Identifier: MIT
# A hole, its pattern, a Thread feature on the first hole and the thread's own
# pattern, all four mirrored or patterned, on the real kernel (mitcad#6745;
# repeated-placed-threads-test.py): a cosmetic M10 and Rc 3/4 listed on each of
# the eight holes, a modelled M10 cut in each.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.repeated_placed_threads
    COMMAND "${Python3_EXECUTABLE}"
            "${CMAKE_CURRENT_SOURCE_DIR}/repeated-placed-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/repeated-placed-threads")
  set_tests_properties(cli.repeated_placed_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
