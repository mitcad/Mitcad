# SPDX-License-Identifier: MIT
# Print Appearance (mitcad#6169): the Linux test's shared input script
# (tools/ui-print-appearance-test.sh, tools/ui-scripts/print-appearance.mitcad-ui).
add_test(NAME app.ui-windows-print-appearance
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-print-appearance-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-print-appearance"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-print-appearance PROPERTIES TIMEOUT 240)
