# SPDX-License-Identifier: MIT
# The Simulate workspace's propeller studies (mitcad#6074, mitcad#6123) in the Floating
# and the Docked layout: the operating point, results, design parameters and kept results;
# the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-propeller
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-propeller-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-propeller"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-propeller PROPERTIES TIMEOUT 460)
