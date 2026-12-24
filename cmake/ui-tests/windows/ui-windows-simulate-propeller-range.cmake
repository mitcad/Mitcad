# SPDX-License-Identifier: MIT
# The Simulate workspace's parameter ranges (mitcad#6123) in the Floating
# and the Docked layout: a range of three pitches solved on a copy, the best step marked and used;
# the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-propeller-range
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-propeller-range-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-propeller-range"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-propeller-range PROPERTIES TIMEOUT 460)
