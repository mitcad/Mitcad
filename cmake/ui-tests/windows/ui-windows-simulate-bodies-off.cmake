# SPDX-License-Identifier: MIT
# A body taken off a study in Edit Study (mitcad#7014) in the Floating and the
# Docked layout: its own settings go with it, the panel says which, and Undo
# brings them back; the Linux test's shared input script
# tools/ui-scripts/simulate-bodies-off.mitcad-ui.
add_test(NAME app.ui-windows-simulate-bodies-off
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-bodies-off-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-bodies-off"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-bodies-off PROPERTIES TIMEOUT 460)
