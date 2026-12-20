# SPDX-License-Identifier: MIT
# 2D drafting hatch by a picked point (mitcad#4746): Hatch typed by its
# alias, a click outside every closed area refused, a click between a
# rectangle and a circle hatching the rectangle with the circle as its
# island, as one undo step; the circle hatched with a pattern of the
# user's own pattern file (mitcad#5015).
add_test(NAME app.ui-windows-drafting-hatch
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-hatch-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-hatch"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-hatch PROPERTIES TIMEOUT 180)
