# SPDX-License-Identifier: MIT
# Knurl (mitcad#4614): the Linux test's shared input script
# (tools/ui-knurl-test.sh, tools/ui-scripts/knurl.mitcad-ui).
add_test(NAME app.ui-windows-knurl
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-knurl-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-knurl"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-knurl PROPERTIES TIMEOUT 420)
