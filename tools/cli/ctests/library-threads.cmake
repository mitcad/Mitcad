# SPDX-License-Identifier: MIT
# The threads of the parts the library generators make (mitcad#6716,
# library-threads-test.py): every part that has a thread in reality has a
# thread feature and is rendered with it, and one without is told; a nut's
# picture, a slot nut of three sizes and a stud made from a supplier's
# solids.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.library_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-threads")
  set_tests_properties(cli.library_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
