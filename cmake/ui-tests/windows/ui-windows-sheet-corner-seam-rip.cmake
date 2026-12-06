# SPDX-License-Identifier: MIT
# Corner Seam and Rip through their panels (mitcad#3378): a Corner Seam of
# two walls picked in the view, opened again for each seam type and for a
# wider gap that trims a wall's bend; a Face Extents rip along a sketch
# line, and a Single Point rip at a sketch point opened again for a point
# clicked on its edge. The Linux test's shared input script
# (tools/ui-sheet-corner-seam-rip-test.sh).
add_test(NAME app.ui-windows-sheet-corner-seam-rip
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-corner-seam-rip-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-corner-seam-rip"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-corner-seam-rip PROPERTIES TIMEOUT 420)
