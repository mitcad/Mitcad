# SPDX-License-Identifier: MIT
# Construction (X) at the sketch cursor (mitcad#3652): the precision
# cursor's construction badge at tool entry and toggled mid-tool, in the
# Floating and the Docked layout; the Linux test's shared input script
# (tools/ui-construction-cursor-test.sh).
add_test(NAME app.ui-windows-construction-cursor
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-construction-cursor-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-construction-cursor"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-construction-cursor PROPERTIES TIMEOUT 600)
