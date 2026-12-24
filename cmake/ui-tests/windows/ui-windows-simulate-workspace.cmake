# SPDX-License-Identifier: MIT
# The Simulate workspace (mitcad#5712): the shared steps of
# tools/ui-scripts/simulate-workspace.mitcad-ui in the Floating and the
# Docked layout, its tabs the study types, a study's Browser row showing its
# type's tab, the glyphs only in the workspace
# (tools/ui-simulate-workspace-test.sh).
add_test(NAME app.ui-windows-simulate-workspace
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-workspace-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-workspace"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-workspace PROPERTIES TIMEOUT 600)
