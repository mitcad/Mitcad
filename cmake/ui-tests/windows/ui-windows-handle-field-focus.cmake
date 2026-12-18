# SPDX-License-Identifier: MIT
# Numeric handles hand the keyboard to their panel fields (mitcad#3828,
# mitcad#3918, GitHub mitcad/Mitcad#1322 and #1325): Extrude's Distance,
# Offset and Distance 2 arrows released, the value editor at a clicked
# arrow (Enter, a press in the view, Esc, a refused text, an expression),
# Revolve's Angle ring, in the Floating and the Docked layout; the Linux
# test's design script.
add_test(NAME app.ui-windows-handle-field-focus
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-handle-field-focus-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-handle-field-focus"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-handle-field-focus PROPERTIES TIMEOUT 600)
