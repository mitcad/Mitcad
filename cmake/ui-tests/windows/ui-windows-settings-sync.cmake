# SPDX-License-Identifier: MIT
# Settings sync (mitcad#1959): the shared steps of
# tools/ui-settings-sync-test.sh against mitcad-cli's stand-in service, in
# two starts of the application.
add_test(NAME app.ui-windows-settings-sync
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-settings-sync-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-settings-sync"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-settings-sync PROPERTIES TIMEOUT 200)
