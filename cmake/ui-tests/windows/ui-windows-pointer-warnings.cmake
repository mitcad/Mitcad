# SPDX-License-Identifier: MIT
# Warnings at the pointer (mitcad#4510): Rename refused while a sketch is
# open shows its reason beside the pointer with Warnings at cursor on, in
# the band only with it off; Show Warning History opens at the click and a
# click elsewhere closes it; both layouts; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-pointer-warnings
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-pointer-warnings-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-pointer-warnings"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-pointer-warnings PROPERTIES TIMEOUT 600)
