# SPDX-License-Identifier: MIT
# A Flange on each free stretch of an edge beside a partial flange
# (mitcad#3752): each stretch picked in the view builds there, an edit
# keeps its stretch until the edge is picked again. The Linux test's
# shared input script (tools/ui-sheet-flange-beside-partial-test.sh).
add_test(NAME app.ui-windows-sheet-flange-beside-partial
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sheet-flange-beside-partial-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sheet-flange-beside-partial"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sheet-flange-beside-partial PROPERTIES TIMEOUT 300)
