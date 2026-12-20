# SPDX-License-Identifier: MIT
# The 2D drafting command line under a drawing's sheet (mitcad#4735): a
# user's alias from the alias file typed, points, U, Enter, Enter again
# (the last command) and Esc, each input the model's drafting_command_line
# on the sheet's paper space, the command one undo step.
add_test(NAME app.ui-windows-drafting-command-line
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-command-line-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-command-line"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-command-line PROPERTIES TIMEOUT 180)
