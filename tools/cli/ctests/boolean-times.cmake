# SPDX-License-Identifier: MIT
# The log of a slow boolean's phases (tools/cli/boolean_times.py,
# mitcad#8149), on a trace written in the test: the reason why it was made a
# second time is shown however long the line is. Under a second.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.boolean_times
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/boolean-times-test.py")
  set_tests_properties(cli.boolean_times PROPERTIES TIMEOUT 60
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
