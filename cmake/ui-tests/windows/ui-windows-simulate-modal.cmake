# SPDX-License-Identifier: MIT
# Modal and buckling studies in the Simulate workspace (mitcad#3276): the shared
# steps of tools/ui-scripts/simulate-modal.mitcad-ui, a modal study of a free
# block solved, its modes read and animated, a buckling study solved
# (tools/ui-simulate-modal-test.sh).
add_test(NAME app.ui-windows-simulate-modal
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-modal-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-modal"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-modal PROPERTIES TIMEOUT 900)
