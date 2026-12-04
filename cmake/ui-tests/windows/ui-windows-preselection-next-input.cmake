# SPDX-License-Identifier: MIT
# A selection made before a command and the input that takes the next
# click (mitcad#3168): the Linux test's shared input script
# (tools/ui-preselection-next-input-test.sh).
add_test(NAME app.ui-windows-preselection-next-input
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-preselection-next-input-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-preselection-next-input"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-preselection-next-input PROPERTIES TIMEOUT 240)
