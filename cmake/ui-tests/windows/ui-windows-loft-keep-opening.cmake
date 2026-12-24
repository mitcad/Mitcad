# SPDX-License-Identifier: MIT
# The Loft panel's Keep Opening (mitcad#5928): offered for a loft between
# two faces, hidden while Closed is ticked, kept through edits, the loft
# hollow while ticked and filled again when cleared. The Linux test's shared
# input script (tools/ui-loft-keep-opening-test.sh).
add_test(NAME app.ui-windows-loft-keep-opening
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-loft-keep-opening-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-loft-keep-opening"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-loft-keep-opening PROPERTIES TIMEOUT 300)
