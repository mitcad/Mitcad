# SPDX-License-Identifier: MIT
# A DXF layout's paper size (mitcad#5032): a drawing read from a DXF file
# opens on a sheet of its layout's paper size, and a sheet made another
# size is written as its layout's paper and read back so.
add_test(NAME app.ui-windows-drafting-layout-paper
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-layout-paper-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-layout-paper"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-layout-paper PROPERTIES TIMEOUT 200)
