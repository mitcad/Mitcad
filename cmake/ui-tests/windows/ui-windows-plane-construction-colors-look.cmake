# SPDX-License-Identifier: MIT
# Pictures of both cases reported for Plane color and Construction curve
# color (mitcad#4770): the plane pick and the sketch, default and chosen
# colours on light and dark backgrounds, the Preferences dialog's Display
# and Sketch pages within 1366 x 690; the Linux and macOS look tests'
# shared scripts (tools/ui-plane-construction-colors-look-test.sh).
add_test(NAME app.ui-windows-plane-construction-colors-look
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-plane-construction-colors-look-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-plane-construction-colors-look"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-plane-construction-colors-look PROPERTIES TIMEOUT 900)
