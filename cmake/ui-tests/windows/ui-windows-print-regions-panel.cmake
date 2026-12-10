# SPDX-License-Identifier: MIT
# The Print Regions panel (mitcad#4002): the shared steps of
# tools/ui-scripts/print-regions-panel.mitcad-ui in the Floating and the
# Docked layout, on a cube's mesh: Cancel writes nothing, a height band
# split into closed pieces, regions painted by angle, height, lasso and
# brush, added to and taken out of, two merged, the colors committed
# (tools/ui-print-regions-panel-test.sh).
add_test(NAME app.ui-windows-print-regions-panel
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-print-regions-panel-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-print-regions-panel"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-print-regions-panel PROPERTIES TIMEOUT 900)
