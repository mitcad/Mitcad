# SPDX-License-Identifier: MIT
# File > Open of a .dwg with 2D content (mitcad#4752): the DWG reader's 2D
# test drawing opened through the import process as a design with its
# drawing, whose Model tab draws a proxy entity's graphics and a
# multileader.
add_test(NAME app.ui-windows-drafting-dwg-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dwg-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dwg-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dwg-open PROPERTIES TIMEOUT 400)
