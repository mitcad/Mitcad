# SPDX-License-Identifier: MIT
# The working context for controllers over live MCP (mitcad#4989): the
# shared flow tools/ui-mcp-context.py through the actual application and
# mitcad-cli.exe mcp --connect, Floating and Docked: mitcad://ui-context
# read and subscribed, Solid and Assembly, a sketch with a command panel in
# it, Finish Sketch and Cancel Sketch back on the tab shown before, a 3D
# sketch, another design, a reconnected bridge, and nothing for a
# connection without the token.
add_test(NAME app.ui-windows-mcp-context
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-mcp-context-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-mcp-context"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-mcp-context PROPERTIES TIMEOUT 600)
