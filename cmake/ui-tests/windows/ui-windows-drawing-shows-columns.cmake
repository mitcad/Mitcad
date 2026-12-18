# SPDX-License-Identifier: MIT
# A base view's Shows list with its Hidden and Tangent columns at the
# drawing panel's narrowest (mitcad#5377): the panel widened for whole
# names, the boxes at the right of every row, one body's hidden lines, Use
# View Style and every box by the keys, in the Floating and the Docked
# layout. The Linux test's shared input script
# (tools/ui-drawing-shows-columns-test.sh).
add_test(NAME app.ui-windows-drawing-shows-columns
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-shows-columns-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-shows-columns"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-shows-columns PROPERTIES TIMEOUT 600)
