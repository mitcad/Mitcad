# SPDX-License-Identifier: MIT
# Boundary, Region, Subtract and Area of 2D drafting (mitcad#5218): regions
# of a frame's area and its island, regions of two circles on Drawing1's
# sheet, the small one subtracted from the big one, the result's area.
add_test(NAME app.ui-windows-drafting-region
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-region-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-region"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-region PROPERTIES TIMEOUT 180)
