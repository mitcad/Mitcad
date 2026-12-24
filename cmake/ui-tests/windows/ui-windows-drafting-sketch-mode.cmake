# SPDX-License-Identifier: MIT
# Sketch Mode on the Model tab (mitcad#5926, mitcad#6203), the shared
# steps tools/ui-scripts/drafting-sketch-mode.mitcad-ui of
# tools/ui-drafting-sketch-mode-test.sh in the Floating and the Docked
# layout: the Sketch Mode tab and its icons, a line drawn, made horizontal
# and dimensioned, its value edited on the Drafting tab.
add_test(NAME app.ui-windows-drafting-sketch-mode
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sketch-mode-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sketch-mode"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sketch-mode PROPERTIES TIMEOUT 300)
