# SPDX-License-Identifier: MIT
# Offset Curve's panel (mitcad#3701): the Linux test's shared input script
# (tools/ui-offset-curve-test.sh, tools/ui-scripts/offset-curve.mitcad-ui).
add_test(NAME app.ui-windows-offset-curve
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-offset-curve-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-offset-curve"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-offset-curve PROPERTIES TIMEOUT 240)
