# SPDX-License-Identifier: MIT
# New Design and a recent design's card on the Start page show their
# design, at launch and after Home, in a new tab too, Floating in German
# and Docked (mitcad#3565, GitHub mitcad/Mitcad#1205), two designs chosen
# again and their tabs closed (mitcad#3821); the Linux test's
# shared input scripts.
add_test(NAME app.ui-windows-start-page-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-open PROPERTIES TIMEOUT 600)
