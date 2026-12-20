# SPDX-License-Identifier: MIT
# A sheet of before looks the same after the upgrade (mitcad#4734): a
# design whose sheet keeps a line and an arc as designs did before the
# paper space opens with them in its paper space, its picture the same as
# the drawing's other sheet with the same drawn now.
add_test(NAME app.ui-windows-drafting-sheet-upgrade
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-sheet-upgrade-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-sheet-upgrade"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-sheet-upgrade PROPERTIES TIMEOUT 180)
