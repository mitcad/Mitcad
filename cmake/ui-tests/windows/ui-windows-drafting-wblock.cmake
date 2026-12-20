# SPDX-License-Identifier: MIT
# Write Block of 2D drafting (mitcad#5223): the Drawing tab's Write Block…
# runs the command line's steps, a line written as objects with Convert to
# block, the file chosen in the save dialog, and the file inserted into
# another drawing.
add_test(NAME app.ui-windows-drafting-wblock
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-wblock-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-wblock"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-wblock PROPERTIES TIMEOUT 180)
