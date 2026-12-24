# SPDX-License-Identifier: MIT
# Home while a drawing or a cut sheet is open (mitcad#6381): the drawing
# closes and the Start page shows, the design's tab leads back to the 3D
# view, in the Floating and the Docked layout; the Linux test's shared
# input script, tools/ui-scripts/drawing-home.mitcad-ui.
add_test(NAME app.ui-windows-drawing-home
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-home-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-home"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-home PROPERTIES TIMEOUT 300)
