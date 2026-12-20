# SPDX-License-Identifier: MIT
# A dimension style's own variables in 2D drafting (mitcad#5031): a
# dimension of 100 made with Linear, then Dimension Style setting the
# current style's DIMTXT to 5 by its option Variable, the variable's
# name and value, as one undo step.
add_test(NAME app.ui-windows-drafting-dim-style
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dim-style-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dim-style"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dim-style PROPERTIES TIMEOUT 180)
