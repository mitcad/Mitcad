# SPDX-License-Identifier: MIT
# Line and Arc in a drawing's view keep what they snap to and follow the
# design, Hatch hatches a closed area, and the sheet exports as PDF
# (mitcad#3323). The Linux test's shared input script
# (tools/ui-drawing-view-sketch-test.sh).
add_test(NAME app.ui-windows-drawing-view-sketch
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drawing-view-sketch-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drawing-view-sketch"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drawing-view-sketch PROPERTIES TIMEOUT 180)
