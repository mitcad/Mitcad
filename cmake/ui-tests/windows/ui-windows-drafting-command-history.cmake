# SPDX-License-Identifier: MIT
# The drafting command line's input history, U typed, a variable typed and
# Match Properties (mitcad#5228): LTSCALE typed and changed, a circle
# drawn, Up recalling C, U undoing the circle through the window's Undo,
# MA copying a line's layer onto another; the command history shown and
# copied (mitcad#5239).
add_test(NAME app.ui-windows-drafting-command-history
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-command-history-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-command-history"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-command-history PROPERTIES TIMEOUT 240)
