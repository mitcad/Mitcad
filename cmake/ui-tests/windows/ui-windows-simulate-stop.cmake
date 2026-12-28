# SPDX-License-Identifier: MIT
# Stopping a solve where the user sees it (mitcad#6426): an airflow and a
# static study stopped by Solve's own button, by Cancel beside the progress
# and by the Browser's menu, in the Floating and the Docked layout; the Linux
# test's shared input script.
add_test(NAME app.ui-windows-simulate-stop
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-stop-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-stop"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-stop PROPERTIES TIMEOUT 400)
