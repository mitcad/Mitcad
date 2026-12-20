# SPDX-License-Identifier: MIT
# 2D drafting: a dynamic block reference's own grips (mitcad#5230): a door
# read from a DXF file, its width grip dragged to 36, its lookup grip's
# choice Narrow taken and its flip grip clicked, one undo step each.
add_test(NAME app.ui-windows-drafting-dynamic-grips
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dynamic-grips-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dynamic-grips"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dynamic-grips PROPERTIES TIMEOUT 240)
