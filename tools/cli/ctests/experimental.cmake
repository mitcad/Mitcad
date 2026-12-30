# SPDX-License-Identifier: MIT
# mitcad-cli without and with --experimental (mitcad#7998): the unfinished
# features named and taken only with it, and a design that uses one the same
# after open, change and save without it (experimental-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(BUILD_TESTING AND Python3_Interpreter_FOUND)
  add_test(NAME cli.experimental
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/experimental-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --design "${PROJECT_SOURCE_DIR}/tools/ui-scripts/simulate-loudspeaker.json"
            --work "${CMAKE_CURRENT_BINARY_DIR}/experimental")
  set_tests_properties(cli.experimental PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
