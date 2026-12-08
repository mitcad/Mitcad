# SPDX-License-Identifier: MIT
# Right clicks on the drawing bar's sheet tabs (mitcad#3644): the tab's
# menu alone, never the 3D view's behind the drawing, in the Floating and
# the Docked layout with the tabs' scroll buttons. The Linux test's shared
# input script (tools/ui-drawing-sheet-tab-menu-test.sh).
add_test(NAME app.ui-windows-drawing-sheet-tab-menu
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-sheet-tab-menu-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-sheet-tab-menu"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-sheet-tab-menu PROPERTIES TIMEOUT 360)
