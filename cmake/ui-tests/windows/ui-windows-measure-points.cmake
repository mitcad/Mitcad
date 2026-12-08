# SPDX-License-Identifier: MIT
# Measure names two fixed points' distance Distance in the panel, the
# History and its copies, a point and an edge's Minimum distance
# (mitcad#3611); the same shared script as Linux and macOS.
add_test(NAME app.ui-windows-measure-points
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-measure-points-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-measure-points"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-measure-points PROPERTIES TIMEOUT 240)
