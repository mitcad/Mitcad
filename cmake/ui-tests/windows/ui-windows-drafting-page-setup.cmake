# SPDX-License-Identifier: MIT
# Page setup in the sheet's panel (mitcad#5225): a sheet's Plot Style
# Table chosen as monochrome.ctb in its panel, and the sheet's red line
# plotted black in the PDF Export Drawing writes.
add_test(NAME app.ui-windows-drafting-page-setup
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-page-setup-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-page-setup"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-page-setup PROPERTIES TIMEOUT 200)
