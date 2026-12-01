# SPDX-License-Identifier: MIT
# Shaft Spline (mitcad#2646): the Linux test's shared input script
# (tools/ui-shaft-spline-test.sh, tools/ui-scripts/shaft-spline.mitcad-ui).
add_test(NAME app.ui-windows-shaft-spline
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-shaft-spline-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-shaft-spline"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-shaft-spline PROPERTIES TIMEOUT 240)
