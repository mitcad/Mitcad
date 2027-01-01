# SPDX-License-Identifier: MIT
# A generated STEP AP214 assembly of 6720 products and 8891 placements
# (mitcad#8130; step-assembly-scale-test.py, step_assembly_scale.py) as
# components, and its small form as one base feature: every copy where the
# file places it, each import one undo step.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.step_assembly_scale
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/step-assembly-scale-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/step-assembly-scale")
  set_tests_properties(cli.step_assembly_scale PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
