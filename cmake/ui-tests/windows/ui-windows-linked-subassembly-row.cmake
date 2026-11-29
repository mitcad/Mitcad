# SPDX-License-Identifier: MIT
# A design linked with its components in a configuration row (mitcad#2695):
# Insert Component > Linked > Whole design in the row Long, then Edit
# Options... to the row Short, one undo step. The Linux test's shared input
# script (tools/ui-linked-subassembly-row-test.sh).
add_test(NAME app.ui-windows-linked-subassembly-row
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-linked-subassembly-row-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-linked-subassembly-row"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-linked-subassembly-row PROPERTIES TIMEOUT 240)
