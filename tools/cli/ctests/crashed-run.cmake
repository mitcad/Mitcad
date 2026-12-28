# SPDX-License-Identifier: MIT
# A crash of mitcad-cli is no passed test (mitcad#6761): the timed probe of
# shell-combined-joint-reported-test.py on a stand-in for the program's run,
# without the kernel (crashed-run-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.crashed_run
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/crashed-run-test.py"
            --work "${CMAKE_CURRENT_BINARY_DIR}/crashed-run")
  set_tests_properties(cli.crashed_run PROPERTIES TIMEOUT 60 ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
