# SPDX-License-Identifier: MIT
# Jog, a step in a sheet (mitcad#7240): the shared steps of
# tools/ui-sheet-jog-test.sh, Floating and Docked.
add_test(NAME app.ui-windows-sheet-jog
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-jog-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-jog"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-jog PROPERTIES TIMEOUT 660)
