# SPDX-License-Identifier: MIT
# Undo, Redo and Delete in Edit Parameters (mitcad#3177, GitHub
# mitcad/Mitcad#1106 and #1107): a committed expression undone with Ctrl+Z
# and redone with Ctrl+Y from the table, Ctrl+Z in a cell's editor undoing
# only the typing, an unused parameter deleted from its row's context menu
# and with the Delete key, a used parameter's Delete refused with the
# delete button's reason. The Linux test's shared input script
# (tools/ui-parameters-undo-delete-test.sh).
add_test(NAME app.ui-windows-parameters-undo-delete
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameters-undo-delete-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameters-undo-delete"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameters-undo-delete PROPERTIES TIMEOUT 300)
