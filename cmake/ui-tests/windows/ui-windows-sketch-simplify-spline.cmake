# SPDX-License-Identifier: MIT
# Simplify Spline (mitcad#5550): a spline from its context menu previewed
# with its original behind it, cancelled, refused at a tolerance of 0,
# simplified as one undo step, undone and redone. The Linux test's shared
# input script (tools/ui-sketch-simplify-spline-test.sh).
add_test(NAME app.ui-windows-sketch-simplify-spline
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-simplify-spline-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-simplify-spline"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-simplify-spline PROPERTIES TIMEOUT 300)
