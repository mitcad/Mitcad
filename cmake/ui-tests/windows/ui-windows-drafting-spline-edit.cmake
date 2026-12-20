# SPDX-License-Identifier: MIT
# Edit Spline of 2D drafting (mitcad#5220): a fit point added by Edit
# Spline and moved by its grip, the spline closed and converted to a
# polyline, each command one undo step.
add_test(NAME app.ui-windows-drafting-spline-edit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-spline-edit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-spline-edit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-spline-edit PROPERTIES TIMEOUT 180)
