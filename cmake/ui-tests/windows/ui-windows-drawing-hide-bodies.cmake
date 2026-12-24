# SPDX-License-Identifier: MIT
# Hide Body, Hide Component and Show Hidden in a drawing view's menu
# (mitcad#6258): the view clicked, all the others, all; shown again. The
# Linux test's shared input script (tools/ui-drawing-hide-bodies-test.sh).
add_test(NAME app.ui-windows-drawing-hide-bodies
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-hide-bodies-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-hide-bodies"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-hide-bodies PROPERTIES TIMEOUT 180)
