# SPDX-License-Identifier: MIT
# Measure and the clipboard of 2D drafting (mitcad#4750): Distance's report
# over the command line, CopyBase of a line picked on Drawing1's sheet and
# PasteClip into Drawing2's sheet at a typed point, one undo step.
add_test(NAME app.ui-windows-drafting-clipboard
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-clipboard-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-clipboard"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-clipboard PROPERTIES TIMEOUT 180)
