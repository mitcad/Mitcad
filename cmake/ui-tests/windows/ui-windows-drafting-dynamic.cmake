# SPDX-License-Identifier: MIT
# 2D drafting dynamic block values (mitcad#5191): a door read from a DXF
# file made 36 wide with Dynamic Value on the command line, then shown
# closed with Visibility State, the width kept.
add_test(NAME app.ui-windows-drafting-dynamic
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dynamic-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dynamic"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dynamic PROPERTIES TIMEOUT 240)
