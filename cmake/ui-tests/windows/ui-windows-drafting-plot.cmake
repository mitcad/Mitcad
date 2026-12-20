# SPDX-License-Identifier: MIT
# Plot to the system's printer (mitcad#4756): Plot typed on the drafting
# command line prints the current sheet, Print with All every sheet, each
# on its plot's paper, into PDF files in place of the print dialog (never a
# printer).
add_test(NAME app.ui-windows-drafting-plot
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-plot-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-plot"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-plot PROPERTIES TIMEOUT 240)
