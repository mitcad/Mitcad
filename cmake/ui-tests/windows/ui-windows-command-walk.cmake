# SPDX-License-Identifier: MIT
# The command walk (mitcad#2793): every command opened and closed again, in
# English, as a command smoke test; the languages have their start tests
# (ui-windows-language-start.cmake).
add_test(NAME app.ui-windows-command-walk
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-command-walk-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Out "${CMAKE_BINARY_DIR}/ui-windows-command-walk"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-command-walk PROPERTIES TIMEOUT 1850)
