# SPDX-License-Identifier: MIT
# Weld (mitcad#2644): a fillet weld between a tee's plates made through the
# Weld panel, the Welds list's row and total, the weld edited to
# intermittent. The Linux test's shared input script (tools/ui-weld-test.sh).
add_test(NAME app.ui-windows-weld
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-weld-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-weld"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-weld PROPERTIES TIMEOUT 360)
