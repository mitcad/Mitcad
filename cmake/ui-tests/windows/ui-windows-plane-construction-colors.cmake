# SPDX-License-Identifier: MIT
# Plane color and Construction curve color (mitcad#4680, mitcad#4770): the
# Linux test's shared scripts (tools/ui-plane-construction-colors-test.sh),
# Floating on a fresh profile, then Docked after a restart with Restore
# Defaults of Display and Sketch.
add_test(NAME app.ui-windows-plane-construction-colors
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-plane-construction-colors-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-plane-construction-colors"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-plane-construction-colors PROPERTIES TIMEOUT 600)
