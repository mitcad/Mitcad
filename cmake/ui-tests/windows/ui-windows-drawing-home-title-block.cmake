# SPDX-License-Identifier: MIT
# A drawing left while its title block is edited with changes (mitcad#6417):
# Home, the commands that show the Start page, another workspace and Close
# Drawing ask first, in the Floating and the Docked layout; the Linux test's
# shared input script, tools/ui-scripts/drawing-home-title-block.mitcad-ui.
add_test(NAME app.ui-windows-drawing-home-title-block
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-home-title-block-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-home-title-block"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-home-title-block PROPERTIES TIMEOUT 300)
