# SPDX-License-Identifier: MIT
# The Docked status bar's three items in either layout (mitcad#2864, GitHub
# mitcad/Mitcad#919): Recompute All's summary in the message band and the
# history, View > Message History with the band full, faded and cleared,
# Help > Diagnostics with the OpenGL renderer; Floating and Docked. The
# Linux test's shared input script (tools/ui-status-items-test.sh).
add_test(NAME app.ui-windows-status-items
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-status-items-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-status-items"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-status-items PROPERTIES TIMEOUT 420)
