# SPDX-License-Identifier: MIT
# Sheet Walls of an Extrude cut and Targets and Sheet Walls of a Combine Cut
# (mitcad#3376): the rows shown, their options and choices, the cuts' sheets
# and Flat Patterns, and each feature opened again with its stored choices.
# The Linux test's shared input script (tools/ui-sheet-walls-test.sh).
add_test(NAME app.ui-windows-sheet-walls
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-walls-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-walls"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-walls PROPERTIES TIMEOUT 420)
