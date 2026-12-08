# SPDX-License-Identifier: MIT
# A Fit Point Spline's tangent handles picked in Sketch Dimension and the
# constraint tools (mitcad#3619): the Linux test's shared input script
# (tools/ui-sketch-spline-handles-test.sh).
add_test(NAME app.ui-windows-sketch-spline-handles
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-spline-handles-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-spline-handles"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-spline-handles PROPERTIES TIMEOUT 600)
