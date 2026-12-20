# SPDX-License-Identifier: MIT
# DXF with Model and Layouts (mitcad#4748): a drawing read from a DXF file
# written back with its model space and its sheet as a layout, and read
# back the same.
add_test(NAME app.ui-windows-drafting-dxf-export
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dxf-export-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dxf-export"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dxf-export PROPERTIES TIMEOUT 200)
