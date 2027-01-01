# SPDX-License-Identifier: MIT
# Edit Feature on a Sheet Cut whose profile was found again, and Measure ended
# by Esc and Close while the model computes, beside a second design's tab, in
# the Floating and the Docked layout (mitcad#8175, GitHub mitcad/Mitcad#2182,
# reported on Windows); the Linux test's shared input script
# (tools/ui-command-tab-sync-test.sh).
add_test(NAME app.ui-windows-command-tab-sync
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-command-tab-sync-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-command-tab-sync"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-command-tab-sync PROPERTIES TIMEOUT 300)
