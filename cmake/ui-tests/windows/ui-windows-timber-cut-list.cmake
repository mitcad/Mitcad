# SPDX-License-Identifier: MIT
# The Cut List of timber (mitcad#7302): the offcuts at a kerf of 3 and 6 mm,
# the longest stock length and the lengths used told apart, the same in the
# CSV, the text, the PDF and the print. The Linux test's shared input script
# (tools/ui-timber-cut-list-test.sh,
# tools/ui-scripts/timber-cut-list.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-timber-cut-list
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name timber-cut-list
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-timber-cut-list"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-timber-cut-list PROPERTIES TIMEOUT 600 RESOURCE_LOCK system_clipboard)
