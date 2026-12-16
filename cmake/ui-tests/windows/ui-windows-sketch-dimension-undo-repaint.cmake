# SPDX-License-Identifier: MIT
# Sketch Dimension on a fresh rectangle after an undo, while the view
# repaints, at 125 % scaling (mitcad#4675, GitHub mitcad/Mitcad#1613: the
# view's repaint faulted while the overlay's changed rows were copied). The
# Linux test's shared input script
# (tools/ui-sketch-dimension-undo-repaint-test.sh).
add_test(NAME app.ui-windows-sketch-dimension-undo-repaint
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-dimension-undo-repaint-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-dimension-undo-repaint"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-dimension-undo-repaint PROPERTIES TIMEOUT 240)
