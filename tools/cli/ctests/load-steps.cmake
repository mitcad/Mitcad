# SPDX-License-Identifier: MIT
# The record of a nonlinear solve's load steps and the comparison of two
# (tools/cli/load_steps.py, mitcad#7147), on solves written in the test:
# under a second.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.load_steps
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/load-steps-test.py")
  set_tests_properties(cli.load_steps PROPERTIES TIMEOUT 60
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
