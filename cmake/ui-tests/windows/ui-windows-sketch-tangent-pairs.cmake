# SPDX-License-Identifier: MIT
# A Tangent between two curves shows a symbol beside each of them
# (mitcad#5894, GitHub mitcad/Mitcad#1839): a slot's end arc tangent to two
# lines shows a symbol of each Tangent, each selected, hovered, deleted and
# undone as its own pair, in the Floating and the Docked layout. The Linux
# test's shared input script (tools/ui-sketch-tangent-pairs-test.sh).
add_test(NAME app.ui-windows-sketch-tangent-pairs
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-tangent-pairs-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-tangent-pairs"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-tangent-pairs PROPERTIES TIMEOUT 600)
