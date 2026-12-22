# SPDX-License-Identifier: MIT
# The file name the printer Microsoft Print to PDF offers for a drawing's
# print job (mitcad#5532): a saved design with one drawing, then one with
# two, printed to that printer (MITCAD_TEST_PRINTER); the driver's save
# dialog read (its offered name and the Windows version recorded as
# RESULT lines) and answered with a PDF path. The jobs' names are checked
# (mitcad#5484). Skipped (77) without the printer.
add_test(NAME app.ui-windows-print-pdf-name
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-print-pdf-name-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-print-pdf-name"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-print-pdf-name PROPERTIES
  TIMEOUT 600 SKIP_RETURN_CODE 77)
