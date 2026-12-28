# SPDX-License-Identifier: MIT
# Named sets of keyboard shortcuts (mitcad#7316): sets made and switched with
# the keyboard in the Floating layout, then after a restart in the Docked
# one, with the text at 150 %; the Linux test's shared input scripts.
add_test(NAME app.ui-windows-shortcut-sets
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-shortcut-sets-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-shortcut-sets"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-shortcut-sets PROPERTIES TIMEOUT 240)
