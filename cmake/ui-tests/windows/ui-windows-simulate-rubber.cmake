# SPDX-License-Identifier: MIT
# Rubber in the Materials window and the Results panel (mitcad#6862) in the
# Floating and the Docked layout: a law given, fitted and drawn, the stretch
# and the force over the movement, in mm and in inches; the Linux test's
# shared input script tools/ui-scripts/simulate-rubber.mitcad-ui.
add_test(NAME app.ui-windows-simulate-rubber
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-rubber-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-rubber"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-rubber PROPERTIES TIMEOUT 460)
