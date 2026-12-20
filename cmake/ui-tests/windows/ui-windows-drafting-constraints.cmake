# SPDX-License-Identifier: MIT
# 2D drafting constraints (mitcad#4753): Geometric Constraint typed by
# its alias leveling a line with Horizontal, Dimensional Constraint
# making it 80 long, each as one undo step.
add_test(NAME app.ui-windows-drafting-constraints
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-constraints-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-constraints"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-constraints PROPERTIES TIMEOUT 180)
