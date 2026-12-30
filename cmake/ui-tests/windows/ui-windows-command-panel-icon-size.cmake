# SPDX-License-Identifier: MIT
# The command panel's icons at a size of their own (mitcad#7665): Joint's and
# Extrude's icon choices at 150 and 200 %, Floating and Docked, kept over a
# restart and taken back. The Linux test's shared input scripts
# (tools/ui-command-panel-icon-size-test.sh).
add_test(NAME app.ui-windows-command-panel-icon-size
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-command-panel-icon-size-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-command-panel-icon-size"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-command-panel-icon-size PROPERTIES TIMEOUT 600)
