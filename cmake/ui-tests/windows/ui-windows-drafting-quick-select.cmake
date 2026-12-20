# SPDX-License-Identifier: MIT
# 2D drafting Quick Select and Select Similar (mitcad#5216): the circles
# on one layer selected by Quick Select and one block's references by
# Select Similar on the command line, Erase taking them each time.
add_test(NAME app.ui-windows-drafting-quick-select
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-quick-select-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-quick-select"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-quick-select PROPERTIES TIMEOUT 240)
