# SPDX-License-Identifier: MIT
# A whole body projected into a sketch clear of it: its outline along the
# sketch's normal, linked, unlinked and as construction geometry (mitcad#8213,
# project-body-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.project_body
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/project-body-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/project-body")
  set_tests_properties(cli.project_body PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
