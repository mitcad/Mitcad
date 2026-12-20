# SPDX-License-Identifier: MIT
# External references loaded when a DXF file opens (mitcad#5192): a file
# with two references opened, the one whose file is there loaded, the
# other not found and said in words.
add_test(NAME app.ui-windows-drafting-xref-open
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-xref-open-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-xref-open"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-xref-open PROPERTIES TIMEOUT 240)
