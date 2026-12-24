# SPDX-License-Identifier: MIT
# The Simulate workspace's beams and shells (mitcad#3280): a study of a column
# made a beam, checked, solved and read; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-simulate-beam
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-beam-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-beam"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-beam PROPERTIES TIMEOUT 600)
