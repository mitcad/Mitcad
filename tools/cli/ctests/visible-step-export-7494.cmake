# SPDX-License-Identifier: MIT
# STEP files of the visible bodies (mitcad#7494; visible-step-export-test.py),
# AP214 and AP242, written and read back: bodies hidden by themselves and
# with their parent left out, one isolated placement of a component placed
# twice written alone, each body where the design has it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.visible_step_export
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/visible-step-export-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/visible-step-export")
  set_tests_properties(cli.visible_step_export PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
