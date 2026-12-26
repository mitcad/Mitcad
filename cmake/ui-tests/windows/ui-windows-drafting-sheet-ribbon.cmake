# SPDX-License-Identifier: MIT
# The Drafting tab beside the Drawing tab on a sheet (mitcad#6208): the 2D
# tools draw on the paper, Dimension says the true size, the tab chosen
# stays, and the Model tab shows Drafting alone; the Linux test's shared
# input scripts, in the Floating and the Docked layout.
add_test(NAME app.ui-windows-drafting-sheet-ribbon
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sheet-ribbon-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sheet-ribbon"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sheet-ribbon PROPERTIES TIMEOUT 360)
