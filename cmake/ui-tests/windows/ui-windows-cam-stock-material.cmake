# SPDX-License-Identifier: MIT
# A setup's Stock Material is a material of the design (mitcad#7215): From
# Body, another material on the body, one picked by hand with the warning, a
# body without a material and a material without cutting values; the Linux
# test's shared input script in both layouts.
add_test(NAME app.ui-windows-cam-stock-material
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-stock-material-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-stock-material"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-stock-material PROPERTIES TIMEOUT 360)
