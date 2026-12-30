# SPDX-License-Identifier: MIT
# The parts of mitcad#7658's report, whose sources have features that fail
# while other geometry remains, with the real geometry kernel: a star knob
# with a head too small for its lobes and three cylinders without the middle
# one name each failed feature with its reason in the insertion's answer and
# as warnings of the placed feature (source-failures-reported-test.py); needs
# git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.source_failures_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/source-failures-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/source-failures-reported")
  set_tests_properties(cli.source_failures_reported PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
