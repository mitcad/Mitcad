# SPDX-License-Identifier: MIT
# Edit Polyline and the polyline grips of 2D drafting (mitcad#5221): a
# polyline closed, a vertex inserted and a segment widened by Edit vertex,
# a vertex added by its grip, spline-fit and decurved.
add_test(NAME app.ui-windows-drafting-pedit
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-pedit-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-pedit"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-pedit PROPERTIES TIMEOUT 180)
