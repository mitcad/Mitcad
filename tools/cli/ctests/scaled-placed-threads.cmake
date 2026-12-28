# SPDX-License-Identifier: MIT
# A hole or boss, its pattern, a cosmetic Thread feature and the thread's own
# pattern, all four patterned at a Size per Step, on the real kernel
# (mitcad#7129; scaled-placed-threads-test.py): the threads query lists the
# thread of every copy at the size and length the copy takes, straight and
# tapering, on a later copy of the bodies too, and none where no size is as
# small as the copy.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.scaled_placed_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/scaled-placed-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/scaled-placed-threads")
  set_tests_properties(cli.scaled_placed_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
