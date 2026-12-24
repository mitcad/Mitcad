# SPDX-License-Identifier: MIT
# File > Revert (mitcad#6256): Cancel keeps the unsaved changes, Revert shows
# the design as last saved with no undo and no autosave left, a file that
# cannot be read leaves the open design as it is. The shared steps of
# tools/ui-revert-test.sh.
add_test(NAME app.ui-windows-revert
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-revert-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-revert" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-revert PROPERTIES TIMEOUT 300)
