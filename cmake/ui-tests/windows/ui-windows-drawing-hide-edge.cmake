# SPDX-License-Identifier: MIT
# Hide Edge in a drawing view's menu and Show Edge… in its panel
# (mitcad#6952): one edge, two at once, shown again by name and all. The
# Linux test's shared input script (tools/ui-drawing-hide-edge-test.sh).
add_test(NAME app.ui-windows-drawing-hide-edge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-hide-edge-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-hide-edge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-hide-edge PROPERTIES TIMEOUT 180)
