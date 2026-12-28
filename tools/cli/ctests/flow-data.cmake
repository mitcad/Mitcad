# SPDX-License-Identifier: MIT
# Flow data of library components (mitcad#7193): a library made in the test
# with a pipe, a tee, a three-way valve and a pump of three settings; the
# check with its printed drops, the index, the parts in two sizes in a design
# saved and opened again, and a library with one fault of each kind refused
# (flow-data-test.py); needs git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.flow_data
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/flow-data-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/flow-data")
  set_tests_properties(cli.flow_data PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
