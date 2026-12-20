# SPDX-License-Identifier: MIT
# The model space on a sheet (mitcad#5584): Plot to Sheet from the Model
# tab at 1:10, Model Space View fitted into a frame on the sheet, the
# Scale of its panel.
add_test(NAME app.ui-windows-drafting-plot-to-sheet-5584
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-plot-to-sheet-5584-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-plot-to-sheet-5584"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-plot-to-sheet-5584 PROPERTIES TIMEOUT 420)
