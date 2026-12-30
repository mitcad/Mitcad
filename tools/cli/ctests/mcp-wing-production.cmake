# SPDX-License-Identifier: MIT
# A wing's stock, skins, openings, joints and control surfaces made, looked at
# and edited through mitcad-cli mcp with the real kernel (mitcad#7785;
# mcp-wing-production-test.py): the reference, each list by itself, refusals,
# the list of parts, the nests, and the saved design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME mcp.wing_production
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mcp-wing-production-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/mcp-wing-production")
  set_tests_properties(mcp.wing_production PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
