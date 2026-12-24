# SPDX-License-Identifier: MIT
# Sketch Mode's circle, arc, radius and angle on the Model tab
# (mitcad#6203), the shared steps
# tools/ui-scripts/drafting-sketch-mode-curves.mitcad-ui of
# tools/ui-drafting-sketch-mode-curves-test.sh: Equal, a radius and an
# angle, Esc in the middle of a tool, Undo and Redo, saved, opened again
# and the radius edited.
add_test(NAME app.ui-windows-drafting-sketch-mode-curves
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sketch-mode-curves-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sketch-mode-curves"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sketch-mode-curves PROPERTIES TIMEOUT 180)
