# SPDX-License-Identifier: MIT
# Delete of a selection that belongs in part to linked designs, in both
# layouts (mitcad#7409).
add_test(NAME app.ui-windows-delete-linked-selection
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-delete-linked-selection-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-delete-linked-selection"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-delete-linked-selection PROPERTIES TIMEOUT 400)
