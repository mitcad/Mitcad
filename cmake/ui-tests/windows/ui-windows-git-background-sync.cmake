# SPDX-License-Identifier: MIT
# Git projects follow their remote by themselves (mitcad#2348): clones of a
# local bare repository; the Start page's background sync takes a newer
# version into a clone that is not open, leaves one with a change not
# recorded, and the open project with an unsaved design does not take it.
# The Linux test's shared input script (tools/ui-git-background-sync-test.sh).
add_test(NAME app.ui-windows-git-background-sync
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-git-background-sync-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-git-background-sync"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-git-background-sync PROPERTIES TIMEOUT 600)
