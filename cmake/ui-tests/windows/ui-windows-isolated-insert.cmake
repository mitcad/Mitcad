# SPDX-License-Identifier: MIT
# Content added while Isolate is on (mitcad#4050): Component from Web's
# download, a new component of the root outside the isolation, joins it in
# the insert's undo step, the status bar says so, and after OK in Move/Copy
# the new component is drawn. The Linux test's shared input script
# (tools/ui-isolated-insert-test.sh).
add_test(NAME app.ui-windows-isolated-insert
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-isolated-insert-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-isolated-insert"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-isolated-insert PROPERTIES TIMEOUT 240)
