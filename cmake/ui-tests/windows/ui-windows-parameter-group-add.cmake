# SPDX-License-Identifier: MIT
# A group's Add User Parameter in Edit Parameters (mitcad#4495): an empty
# row at the top of the right-clicked group, the parameter made in that
# group by Enter, by leaving the row and by Edit Formula…, two groups of
# the same name told apart, an unfinished row kept, Undo and Redo. The
# Linux test's shared input script (tools/ui-parameter-group-add-test.sh).
add_test(NAME app.ui-windows-parameter-group-add
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameter-group-add-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameter-group-add"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameter-group-add PROPERTIES TIMEOUT 300)
