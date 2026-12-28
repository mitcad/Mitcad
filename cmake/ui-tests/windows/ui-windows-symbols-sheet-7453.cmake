# SPDX-License-Identifier: MIT
# Symbols on a drawing's sheet (mitcad#7453): Add Symbol's points on the
# sheet's grid and on a view's edges, ended by Esc, a right click and Enter
# on the sheet; a placed symbol hovered, selected, dragged onto the grid,
# turned in Properties and deleted. In the Floating layout.
# The Linux test is tools/ui-symbols-sheet-7453-test.sh.
add_test(NAME app.ui-windows-symbols-sheet-7453
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-symbols-sheet-7453-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-symbols-sheet-7453" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-symbols-sheet-7453 PROPERTIES TIMEOUT 120)
