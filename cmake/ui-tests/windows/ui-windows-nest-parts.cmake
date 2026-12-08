# SPDX-License-Identifier: MIT
# Nest Parts (mitcad#3698): the Linux test's shared input script
# (tools/ui-nest-parts-test.sh, tools/ui-scripts/nest-parts.mitcad-ui): the
# dialog lays two boards out on a stock sheet, the copies are drawn and a
# face clicked on a copy selects its board's own face.
add_test(NAME app.ui-windows-nest-parts
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-nest-parts-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-nest-parts"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-nest-parts PROPERTIES TIMEOUT 360)
