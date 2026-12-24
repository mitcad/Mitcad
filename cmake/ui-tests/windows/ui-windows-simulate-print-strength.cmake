# SPDX-License-Identifier: MIT
# The Simulate workspace's print strength studies (mitcad#5986): a print
# strength study made in the Floating and the Docked layout, its print
# settings read with each value's source, a value of its own written into
# the body's print settings with Use in Print Settings, checked, solved and
# its printed safety factors shown; the Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-print-strength
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-print-strength-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-print-strength"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-print-strength PROPERTIES TIMEOUT 900)
