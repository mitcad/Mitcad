# SPDX-License-Identifier: MIT
# The Simulate workspace's thermal studies (mitcad#3277): a thermal study made,
# checked, solved and read, and a thermal stress study taking its
# temperatures; the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-thermal
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-thermal-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-thermal"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-thermal PROPERTIES TIMEOUT 300)
