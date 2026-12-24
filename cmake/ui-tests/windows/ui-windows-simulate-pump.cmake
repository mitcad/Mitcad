# SPDX-License-Identifier: MIT
# The Simulate workspace's pump studies (mitcad#6075) in the Floating
# and the Docked layout: the operating point, results with the arrows at a blade, a given throat area and the eye;
# the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-pump
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-pump-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-pump"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-pump PROPERTIES TIMEOUT 460)
