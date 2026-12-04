# SPDX-License-Identifier: MIT
# Click adds to the selection in the 3D view (mitcad#3242): Preferences ›
# General's choice off, on and off again, plain clicks adding and removing
# faces, empty space and Esc clearing, a window, a right click, a command's
# input and sketch mode keeping their rules; the Linux test's shared input
# script (tools/ui-view-click-adds-test.sh).
add_test(NAME app.ui-windows-view-click-adds
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-click-adds-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-view-click-adds"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-click-adds PROPERTIES TIMEOUT 600)
