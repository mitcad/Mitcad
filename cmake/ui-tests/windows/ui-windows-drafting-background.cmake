# SPDX-License-Identifier: MIT
# The backgrounds of 2D drafting (mitcad#5227): a dark model space
# background and a colored paper chosen in Preferences › Display on the
# Light theme, the line's ink white on it and the paper in its color, then
# both back to their defaults.
add_test(NAME app.ui-windows-drafting-background
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-background-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-background"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-background PROPERTIES TIMEOUT 210)
