# SPDX-License-Identifier: MIT
# Convert to Curve (mitcad#3633): a path of lines from the Sketch tab's
# Modify menu previewed, cancelled, refused at a tight tolerance, made one
# spline as one undo step, undone and redone. The
# Linux test's shared input script (tools/ui-sketch-convert-curve-test.sh).
add_test(NAME app.ui-windows-sketch-convert-curve
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-convert-curve-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-convert-curve"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-convert-curve PROPERTIES TIMEOUT 300)
