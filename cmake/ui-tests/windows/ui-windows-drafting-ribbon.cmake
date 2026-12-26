# SPDX-License-Identifier: MIT
# The Model tab's ribbon of 2D drafting (mitcad#5348): the Model tab shows
# the Drafting tab with its groups, Line and Rectangle draw from their
# buttons by picks, and a sheet's tab brings the sheet's two tabs back.
add_test(NAME app.ui-windows-drafting-ribbon
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-ribbon-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-ribbon"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-ribbon PROPERTIES TIMEOUT 180)
