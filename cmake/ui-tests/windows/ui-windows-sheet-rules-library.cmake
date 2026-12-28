# SPDX-License-Identifier: MIT
# Sheet rules kept in libraries (mitcad#6984): the Sheet Rules Library
# window, library rules picked in Face and the Browser's Copy to. The Linux
# test's shared input script (tools/ui-sheet-rules-library-test.sh).
add_test(NAME app.ui-windows-sheet-rules-library
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-rules-library-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-rules-library"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-rules-library PROPERTIES TIMEOUT 600)
