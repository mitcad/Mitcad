# SPDX-License-Identifier: MIT
# Toolpath patterns by picks in the view (mitcad#7227): a row along a picked
# edge, its quantity a parameter, and copies turned about a pin's axis. The
# Linux test's shared input script (tools/ui-cam-pattern-axis-test.sh).
add_test(NAME app.ui-windows-cam-pattern-axis
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-pattern-axis-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-pattern-axis"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-pattern-axis PROPERTIES TIMEOUT 420)
