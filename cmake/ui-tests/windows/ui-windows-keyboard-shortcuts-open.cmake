# SPDX-License-Identifier: MIT
# Keyboard Shortcuts open beside the work, the workspaces' keys and Fixed by
# its key from Design (mitcad#7828, GitHub mitcad/Mitcad#2076), in the
# Floating and the Docked layout; the Linux test's shared input scripts
# (tools/ui-keyboard-shortcuts-open-test.sh).
add_test(NAME app.ui-windows-keyboard-shortcuts-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-keyboard-shortcuts-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-keyboard-shortcuts-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-keyboard-shortcuts-open PROPERTIES TIMEOUT 660)
