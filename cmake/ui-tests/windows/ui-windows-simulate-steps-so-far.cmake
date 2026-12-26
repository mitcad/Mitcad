# SPDX-License-Identifier: MIT
# A study's eye before its first solve, and a nonlinear study's load steps
# while it is solved (mitcad#6969): the Linux test's shared input script
# (tools/ui-simulate-steps-so-far-test.sh).
add_test(NAME app.ui-windows-simulate-steps-so-far
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-steps-so-far-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-steps-so-far"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-steps-so-far PROPERTIES TIMEOUT 360)
