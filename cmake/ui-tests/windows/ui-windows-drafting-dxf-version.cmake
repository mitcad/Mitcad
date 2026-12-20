# SPDX-License-Identifier: MIT
# DXF with Model and Layouts in a DXF version chosen (mitcad#5131): an
# R2018 drawing written in its own version, the save dialog's first file
# type, and in R2000 chosen there, each read back in its version.
add_test(NAME app.ui-windows-drafting-dxf-version
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-dxf-version-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-dxf-version"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-dxf-version PROPERTIES TIMEOUT 240)
