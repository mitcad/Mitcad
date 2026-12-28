# SPDX-License-Identifier: MIT
# Silhouette Curve's panel (mitcad#7003): the Linux test's shared input script
# (tools/ui-silhouette-curve-test.sh, tools/ui-scripts/silhouette-curve.mitcad-ui).
add_test(NAME app.ui-windows-silhouette-curve
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-silhouette-curve-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-silhouette-curve"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-silhouette-curve PROPERTIES TIMEOUT 240)
