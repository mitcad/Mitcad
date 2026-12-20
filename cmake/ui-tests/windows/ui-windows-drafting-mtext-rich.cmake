# SPDX-License-Identifier: MIT
# Rich multiline texts of 2D drafting (mitcad#5222): Multiline Text in two
# columns with a list and a stack in the in-place editor, edited shown
# formatted, and a masked text over a line.
add_test(NAME app.ui-windows-drafting-mtext-rich
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-mtext-rich-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-mtext-rich"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-mtext-rich PROPERTIES TIMEOUT 180)
