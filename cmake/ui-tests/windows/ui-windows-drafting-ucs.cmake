# SPDX-License-Identifier: MIT
# User coordinate systems on the Model tab (mitcad#4902): the UCS icon of
# the world's coordinates, UCS by two points typed and the icon turned,
# UCS with Enter back to the world's, the grid in a UCS turned 30 degrees.
add_test(NAME app.ui-windows-drafting-ucs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-ucs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-ucs"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-ucs PROPERTIES TIMEOUT 180)
