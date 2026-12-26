# SPDX-License-Identifier: MIT
# Delete and Ctrl+Z in 2D drafting (mitcad#6791): on the Model tab a selected
# line is erased and brought back with the focus on the drawing area and in
# the command line's empty field, with text in the field the keys edit it; in
# Sketch Mode and on a sheet too.
add_test(NAME app.ui-windows-drafting-keys-6791
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-keys-6791-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-keys-6791"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-keys-6791 PROPERTIES TIMEOUT 180)
