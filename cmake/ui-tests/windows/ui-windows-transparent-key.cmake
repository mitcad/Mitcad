# SPDX-License-Identifier: MIT
# Transparent by a key (mitcad#7412): selections from the Browser and the
# view, a key saved before for another command and another key given in the
# Floating layout, then after a restart in the Docked one; the Linux test's
# shared input scripts.
add_test(NAME app.ui-windows-transparent-key
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-transparent-key-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-transparent-key"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-transparent-key PROPERTIES TIMEOUT 240)
