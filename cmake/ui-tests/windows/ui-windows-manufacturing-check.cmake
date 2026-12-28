# SPDX-License-Identifier: MIT
# Manufacturing Check (mitcad#7292): components checked by their methods, a
# finding shown in the view, a method and a limit changed, an edit that
# cures a finding, the check kept and opened again. The Linux test's shared
# input script (tools/ui-manufacturing-check-test.sh).
add_test(NAME app.ui-windows-manufacturing-check
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-manufacturing-check-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-manufacturing-check"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-manufacturing-check PROPERTIES TIMEOUT 400)
