# SPDX-License-Identifier: MIT
# Sketch Offset's Maintain Source Construction Mode (mitcad#3835,
# mitcad#3949): the shared steps of
# tools/ui-sketch-offset-construction-test.sh on Windows, Floating from
# fresh settings, Docked after a restart and Floating again, the check
# kept by OK and not by Cancel.
add_test(NAME app.ui-windows-sketch-offset-construction
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-offset-construction-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-offset-construction"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-offset-construction PROPERTIES TIMEOUT 900)
