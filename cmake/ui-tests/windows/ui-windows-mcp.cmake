# SPDX-License-Identifier: MIT
# Live MCP for debugging (mitcad#265): the actual application and
# mitcad-cli.exe mcp --connect. Without a folder for designs: no second
# socket on the listener's port, the catalog, an inline import, an export
# refused; with one: the flow of Linux and macOS, tools/ui-mcp-live.py.
add_test(NAME app.ui-windows-mcp
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-mcp-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-mcp"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-mcp PROPERTIES TIMEOUT 600)
