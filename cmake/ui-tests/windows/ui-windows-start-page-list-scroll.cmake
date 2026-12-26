# SPDX-License-Identifier: MIT
# The Start page's designs scroll in a list of their own, not the whole page
# (mitcad#6967): 24 designs as cards and as list rows, with the wheel and the
# keyboard, in the Floating and the Docked layout; the Linux test's shared
# input script (tools/ui-start-page-list-scroll-test.sh).
add_test(NAME app.ui-windows-start-page-list-scroll
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-start-page-list-scroll-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-start-page-list-scroll"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-start-page-list-scroll PROPERTIES TIMEOUT 300)
