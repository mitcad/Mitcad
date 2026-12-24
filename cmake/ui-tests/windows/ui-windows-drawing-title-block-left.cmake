# SPDX-License-Identifier: MIT
# A title block being edited with changes when another drawing or sheet is
# chosen, or the design is closed (mitcad#6418), in the Floating and the
# Docked layout; the Linux test's shared input script,
# tools/ui-scripts/drawing-title-block-left.mitcad-ui.
add_test(NAME app.ui-windows-drawing-title-block-left
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-title-block-left-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-title-block-left"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-title-block-left PROPERTIES TIMEOUT 300)
