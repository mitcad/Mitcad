# SPDX-License-Identifier: MIT
# The High-contrast pointer (mitcad#3368): Preferences › Display's choice
# turned on and off, the 3D view's arrow and the Line tool's cross in their
# high-contrast forms with the same hot spots, at ratio 1 and 1.25; the
# Linux test's shared input script (tools/ui-high-contrast-pointer-test.sh).
add_test(NAME app.ui-windows-high-contrast-pointer
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-high-contrast-pointer-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-high-contrast-pointer"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-high-contrast-pointer PROPERTIES TIMEOUT 600)
