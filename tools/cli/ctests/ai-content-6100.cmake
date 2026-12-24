# SPDX-License-Identifier: MIT
# mitcad-cli ai-content (mitcad#6100): a design's AI assistant content
# listed, shown, approved at a terminal only and revoked, and what the
# headless MCP server then gives an assistant (ai-content-test.py). The
# terminal is a pseudo-terminal, which Windows' Python does not have.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND AND UNIX)
  add_test(NAME cli.ai_content_6100
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/ai-content-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --picture "${PROJECT_SOURCE_DIR}/app/branding/png/mitcad-32.png"
            --work "${CMAKE_CURRENT_BINARY_DIR}/ai-content-6100")
  set_tests_properties(cli.ai_content_6100 PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
