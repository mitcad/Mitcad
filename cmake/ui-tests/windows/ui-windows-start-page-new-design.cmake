# SPDX-License-Identifier: MIT
# New Design and Ctrl+N on the Start page after several returns to it in a
# project session (mitcad#5067): each leaves the page and shows the new
# design's name in the Projects panel, in the Floating and the Docked
# layout; the Linux test's shared input script.
add_test(NAME app.ui-windows-start-page-new-design
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-new-design-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-new-design"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-new-design PROPERTIES TIMEOUT 600)
