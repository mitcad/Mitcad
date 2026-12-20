# SPDX-License-Identifier: MIT
# A drawing table split into blocks side by side (mitcad#5596): Split After
# Rows, Repeat Header, Split Direction and Split Gap (mm) in the table's
# panel, the column-border drag in the second block and Split After Rows
# cleared, each one undo step, in the Floating and the Docked layout with
# the drawing panel at its least width. The Linux test's shared input
# script (tools/ui-drawing-table-split-test.sh).
add_test(NAME app.ui-windows-drawing-table-split
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-table-split-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-table-split"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-table-split PROPERTIES TIMEOUT 480)
