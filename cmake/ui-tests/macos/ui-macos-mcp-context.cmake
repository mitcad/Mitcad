# SPDX-License-Identifier: MIT
# The working context for controllers over live MCP (mitcad#4989): the
# shared flow tools/ui-mcp-context.py through the actual bridge in the Qt
# frontend, Floating and Docked: mitcad://ui-context read and subscribed,
# Solid and Assembly, a sketch with a command panel in it, Finish Sketch and
# Cancel Sketch back on the tab shown before, a 3D sketch, another design,
# a reconnected bridge, and nothing for a connection without the token.
if(APPLE AND BUILD_TESTING AND MITCAD_MACOS_UI_TESTS AND TARGET mitcad AND TARGET mitcad-cli AND BASH_EXECUTABLE)
  add_test(NAME app.ui-macos-mcp-context
    COMMAND "${BASH_EXECUTABLE}" "${CMAKE_SOURCE_DIR}/tools/ui-macos-mcp-context-test.sh"
            "$<TARGET_FILE:mitcad>" "$<TARGET_FILE:mitcad-cli>" "${CMAKE_BINARY_DIR}/ui-macos-mcp-context")
  set_tests_properties(app.ui-macos-mcp-context PROPERTIES
    TIMEOUT 720 SKIP_RETURN_CODE 77 RESOURCE_LOCK macos_desktop ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
