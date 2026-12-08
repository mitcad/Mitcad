# SPDX-License-Identifier: MIT
# Preferences > General > Start action at launch (mitcad#3546, mitcad#3738):
# Open last design, a missing one, no recent design, Browse for a file and
# New design, and a launch with a file; the Linux test's shared input
# scripts (tools/ui-start-action-test.sh).
add_test(NAME app.ui-windows-start-action
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-action-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-action"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-action PROPERTIES TIMEOUT 600)
