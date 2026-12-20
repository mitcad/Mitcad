# SPDX-License-Identifier: MIT
# 2D drafting Quick Select and Select Similar on a large model space
# (mitcad#5315): on 100 000 lines on five layers, Quick Select of the lines
# on one layer and Select Similar from one line each select 20 000 lines,
# the command line's answer and the selection's highlight each under the
# test's frame limit.
add_test(NAME app.ui-windows-drafting-quick-select-large
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-quick-select-large-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-quick-select-large"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-quick-select-large PROPERTIES TIMEOUT 300)
