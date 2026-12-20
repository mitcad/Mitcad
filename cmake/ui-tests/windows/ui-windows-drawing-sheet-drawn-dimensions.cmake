# SPDX-License-Identifier: MIT
# Snaps and picks on geometry drawn on the sheet (mitcad#5553): a rectangle
# and a circle drawn on a sheet, dimensioned by clicks on them, then the
# corner dragged. The Linux test's shared input script
# (tools/ui-drawing-sheet-drawn-dimensions-test.sh).
add_test(NAME app.ui-windows-drawing-sheet-drawn-dimensions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-sheet-drawn-dimensions-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-sheet-drawn-dimensions"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-sheet-drawn-dimensions PROPERTIES TIMEOUT 300)
