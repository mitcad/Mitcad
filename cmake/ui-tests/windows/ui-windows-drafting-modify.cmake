# SPDX-License-Identifier: MIT
# The 2D drafting modify commands (mitcad#4741): Move and Rotate of a line
# selected by a click on the sheet, a polar Array of a circle, each one
# undo step of the model's drafting_command_line, and the sheet's picture.
add_test(NAME app.ui-windows-drafting-modify
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-modify-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-modify"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-modify PROPERTIES TIMEOUT 180)
