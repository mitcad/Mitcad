# SPDX-License-Identifier: MIT
# Chamfer's Type Vertex in the panel (mitcad#4022): a corner with Equal
# Distance and a corner with Three Distances added from the panel, each
# reopened for an edit, save and reopen keeping them. The Linux test's
# shared input script (tools/ui-vertex-chamfer-panel-test.sh).
add_test(NAME app.ui-windows-vertex-chamfer-panel
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-vertex-chamfer-panel-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-vertex-chamfer-panel"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-vertex-chamfer-panel PROPERTIES TIMEOUT 420)
