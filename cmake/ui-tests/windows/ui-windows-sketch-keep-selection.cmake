# SPDX-License-Identifier: MIT
# The selection kept across constraint commands (mitcad#3232): one selected
# line through Horizontal/Vertical, Construction and Tangent, several
# selected lines, a merged point; the Linux test's shared input script.
add_test(NAME app.ui-windows-sketch-keep-selection
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-keep-selection-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-keep-selection"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-keep-selection PROPERTIES TIMEOUT 240)
