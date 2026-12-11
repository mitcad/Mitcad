# SPDX-License-Identifier: MIT
# The origin planes drawn over the bodies while Create Sketch waits for a
# plane (mitcad#4299, GitHub mitcad/Mitcad#1376): on the reported square
# tube in the Home view the planes are drawn over it, a click inside XY's
# square starts the sketch on XY, a click on a face beside the squares on
# that face, the pick list still offers a face under XY's square, and Esc
# draws the planes as before, in the Floating and the Docked layout; the
# Linux test's shared input script (tools/ui-sketch-planes-over-test.sh).
add_test(NAME app.ui-windows-sketch-planes-over
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-planes-over-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-planes-over"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-planes-over PROPERTIES TIMEOUT 600)
