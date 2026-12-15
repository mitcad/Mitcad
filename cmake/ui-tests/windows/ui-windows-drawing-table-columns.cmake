# SPDX-License-Identifier: MIT
# A drawing table's columns (mitcad#4758): Column Order's Move Up and Move
# Down, a column's Column Header, Column Width (mm) and Alignment, the
# table's Row Height (mm) and the drag of the last column's border on the
# sheet, each one undo step, in the Floating and the Docked layout with
# the drawing panel at its least width. The Linux test's shared input
# script (tools/ui-drawing-table-columns-test.sh).
add_test(NAME app.ui-windows-drawing-table-columns
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-table-columns-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-table-columns"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-table-columns PROPERTIES TIMEOUT 480)
