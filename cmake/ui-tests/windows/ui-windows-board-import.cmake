# SPDX-License-Identifier: MIT
# Circuit boards from .kicad_pcb files (mitcad#2648): File > Import of the
# reader's sample board into a new design asks Insert Board, whose defaults
# link the board with its three parts. The Linux test's shared input script
# (tools/ui-board-import-test.sh).
add_test(NAME app.ui-windows-board-import
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-board-import-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-board-import"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-board-import PROPERTIES TIMEOUT 300)
