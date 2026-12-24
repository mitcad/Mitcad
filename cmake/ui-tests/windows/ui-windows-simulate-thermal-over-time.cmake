# SPDX-License-Identifier: MIT
# Thermal studies over time in the Simulate workspace (mitcad#6152) in the
# Floating and the Docked layout: set up, solved, shown at a time, animated
# and as the probes' curves; the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-thermal-over-time
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-thermal-over-time-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-thermal-over-time"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-thermal-over-time PROPERTIES TIMEOUT 460)
