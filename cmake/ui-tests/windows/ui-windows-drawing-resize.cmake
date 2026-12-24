# SPDX-License-Identifier: MIT
# The window resized, maximized and restored while a drawing is open
# (mitcad#6380): none of the orientation cube's controls above the drawing
# at any turn of the event loop, the version watermark above the sheet, the
# controls at work after Close Drawing, and a drawing made from the Start
# page, in the Floating and the Docked layout; the Linux test's shared
# input script, tools/ui-scripts/drawing-resize.mitcad-ui.
add_test(NAME app.ui-windows-drawing-resize
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-resize-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-resize"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-resize PROPERTIES TIMEOUT 300)
