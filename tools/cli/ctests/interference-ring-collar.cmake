# SPDX-License-Identifier: MIT
# The interference check of a ring joined with a collar and a coaxial pin
# wider than its eye answers the volume they share at every reported
# diameter (mitcad#6097; interference-ring-collar-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.interference_ring_collar
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/interference-ring-collar-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/interference-ring-collar")
  set_tests_properties(cli.interference_ring_collar PROPERTIES TIMEOUT 200
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
