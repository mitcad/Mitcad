# SPDX-License-Identifier: MIT
# Drop studies in the app (mitcad#7011) in the Floating and the Docked layout:
# one made by a script keeps its settings; a plastic case dropped on its corner
# is set up, solved and read, its motion played; the Linux test's shared input
# script tools/ui-scripts/simulate-drop.mitcad-ui.
add_test(NAME app.ui-windows-simulate-drop
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-drop-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-drop"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-drop PROPERTIES TIMEOUT 900)
