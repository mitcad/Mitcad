# SPDX-License-Identifier: MIT
# Measure's Points on Faces (mitcad#4114): two clicks on two curved faces
# read the Distance between the clicked points with Δx, Δy and Δz, the
# third click starts a new pair, in the Floating and the Docked layout; the
# same shared script as Linux.
add_test(NAME app.ui-windows-measure-face-points
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-measure-face-points-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-measure-face-points"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-measure-face-points PROPERTIES TIMEOUT 400)
