# SPDX-License-Identifier: MIT
# What a Wing and a Wing Structure refuse and what they warn of (mitcad#7196;
# wing-validation-test.py), with the real kernel through mitcad-cli mcp:
# invalid airfoils, spans, wingtips, formulas, skins and spars are refused in
# words and leave the design as it was; what only does not fit is made and
# warned of.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.wing_validation
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/wing-validation-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/wing-validation")
  set_tests_properties(cli.wing_validation PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
