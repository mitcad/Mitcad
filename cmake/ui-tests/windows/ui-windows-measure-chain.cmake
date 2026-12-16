# SPDX-License-Identifier: MIT
# Measure's reset by a click on empty space and its chain by Ctrl + click
# (mitcad#5069): with two picks, Ctrl + click makes Selection 2 the new
# Selection 1 and the clicked item the new Selection 2 (vertices, edges,
# faces, bodies, Points on Faces), a click on empty space clears the picks
# and the History keeps its rows, in the Floating and the Docked layout;
# the same shared script as Linux.
add_test(NAME app.ui-windows-measure-chain
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-measure-chain-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-measure-chain"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-measure-chain PROPERTIES TIMEOUT 540)
