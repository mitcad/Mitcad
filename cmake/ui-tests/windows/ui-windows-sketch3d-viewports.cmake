# SPDX-License-Identifier: MIT
# Multiple Viewports of a 3D sketch (mitcad#7663): four viewports of one
# sketch, drawn, dragged and undone in all of them, Floating and Docked. The
# Linux test's shared input script (tools/ui-sketch3d-viewports-test.sh).
add_test(NAME app.ui-windows-sketch3d-viewports
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch3d-viewports-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch3d-viewports"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch3d-viewports PROPERTIES TIMEOUT 540)
