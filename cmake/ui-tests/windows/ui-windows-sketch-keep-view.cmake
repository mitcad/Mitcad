# SPDX-License-Identifier: MIT
# Preferences › Sketch › Look at the sketch plane when a sketch opens
# (mitcad#5163): off, Create Sketch and Edit Sketch keep the camera; the
# same shared script as Linux.
add_test(NAME app.ui-windows-sketch-keep-view
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-keep-view-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-keep-view"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-keep-view PROPERTIES TIMEOUT 300)
