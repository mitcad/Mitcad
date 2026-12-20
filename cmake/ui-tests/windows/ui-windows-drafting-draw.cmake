# SPDX-License-Identifier: MIT
# The 2D drafting draw commands (mitcad#4740): every draw command typed on
# a sheet's command line and a circle's center snapped to an intersection, each the model's drafting_command_line
# on the sheet's paper space, each command one undo step.
add_test(NAME app.ui-windows-drafting-draw
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-draw-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-draw"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-draw PROPERTIES TIMEOUT 240)
