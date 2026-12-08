# SPDX-License-Identifier: MIT
# Flange's sizes as dimensions in the view (mitcad#3717): the flange
# edited shows its six sizes with their values where each is measured, and
# they follow the panel's changed values. The Linux test's shared input
# script (tools/ui-sheet-flange-sizes-test.sh).
add_test(NAME app.ui-windows-sheet-flange-sizes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-flange-sizes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-flange-sizes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-flange-sizes PROPERTIES TIMEOUT 240)
