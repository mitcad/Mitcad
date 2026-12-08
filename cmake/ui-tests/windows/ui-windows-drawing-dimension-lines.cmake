# SPDX-License-Identifier: MIT
# A drawing dimension's own texts on lines of their own (mitcad#3664): Text
# Before, Text After with a line break and Replace Value of two lines in a
# diameter's panel. The Linux test's shared input script
# (tools/ui-drawing-dimension-lines-test.sh).
add_test(NAME app.ui-windows-drawing-dimension-lines
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-dimension-lines-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-dimension-lines"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-dimension-lines PROPERTIES TIMEOUT 240)
