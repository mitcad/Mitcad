# SPDX-License-Identifier: MIT
# 2D drafting dimensions (mitcad#4745): Linear typed by its alias, clicks
# on a line's ends and above them making a dimension of 100, and Aligned on
# the line clicked away from its ends, each as one undo step.
add_test(NAME app.ui-windows-drafting-dimensions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dimensions-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dimensions"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dimensions PROPERTIES TIMEOUT 180)
