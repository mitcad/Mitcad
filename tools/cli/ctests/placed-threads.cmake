# SPDX-License-Identifier: MIT
# The threads of a cosmetic Thread feature that a pattern repeats alone, on
# the real kernel (mitcad#6742; placed-threads-test.py): an M10 and an Rc 3/4
# thread on the first of four holes of a pattern of the plain hole, the thread
# alone patterned over the same places by a Rectangular and a Table Pattern,
# each listed on every hole, the Rc's along its own cone.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.placed_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/placed-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/placed-threads")
  set_tests_properties(cli.placed_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
