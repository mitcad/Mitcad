# SPDX-License-Identifier: MIT
# The target Lightest in the Simulate workspace (mitcad#6645): Topology
# Settings and Optimize Infill with Target Lightest, both solved, their
# numbers in Results, in the Floating and the Docked layout; the Linux
# test's shared input script.
add_test(NAME app.ui-windows-simulate-lightest
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-lightest-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-lightest"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-lightest PROPERTIES TIMEOUT 900)
