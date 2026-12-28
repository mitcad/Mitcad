# SPDX-License-Identifier: MIT
# A wing with its ribs and spars made, looked at and edited through mitcad-cli
# mcp with the real kernel (mitcad#7196; mcp-wing-structure-test.py): the
# reference, sections, a wingtip, the parts' bodies, components, names and
# materials, overrides, a spar's sizes, what does not fit, parameters, and
# the saved design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME mcp.wing_structure
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-wing-structure-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-wing-structure")
  set_tests_properties(mcp.wing_structure PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
