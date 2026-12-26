# SPDX-License-Identifier: MIT
# A title block being edited when Undo, Redo or Delete takes its sheet or its
# drawing away (mitcad#6420), in the Floating and the Docked layout; the Linux
# test's shared input script,
# tools/ui-scripts/drawing-title-block-gone.mitcad-ui.
add_test(NAME app.ui-windows-drawing-title-block-gone
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-title-block-gone-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-title-block-gone"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-title-block-gone PROPERTIES TIMEOUT 300)
