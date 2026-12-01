# SPDX-License-Identifier: MIT
# Midsurface (mitcad#2643): the Linux test's shared input script
# (tools/ui-midsurface-test.sh, tools/ui-scripts/midsurface.mitcad-ui).
add_test(NAME app.ui-windows-midsurface
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-midsurface-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-midsurface"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-midsurface PROPERTIES TIMEOUT 240)
