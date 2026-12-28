# SPDX-License-Identifier: MIT
# The windows of sheet cutting (mitcad#7222): the Linux test's shared input
# script (tools/ui-sheet-cutting-test.sh,
# tools/ui-scripts/sheet-cutting.mitcad-ui) in the Floating and the Docked
# layout: Nest Flat Patterns, the cut sheet's panel and Nest Parts, in
# millimetres and in inches.
add_test(NAME app.ui-windows-sheet-cutting
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-cutting-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-cutting"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-cutting PROPERTIES TIMEOUT 360)
