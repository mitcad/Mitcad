# SPDX-License-Identifier: MIT
# Shared Convert to Curve options and independent end conditions test (mitcad#4301).
add_test(NAME app.ui-windows-sketch-convert-curve-options
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-convert-curve-options-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-convert-curve-options"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-convert-curve-options PROPERTIES TIMEOUT 540)
