# SPDX-License-Identifier: MIT
# Optimize Infill in the Simulate workspace (mitcad#6068): a print strength
# study's infill optimized in the Floating and the Docked layout, its zones
# in Results, in the body's print settings and in a 3MF for a slicer; the
# Linux test's shared input script.
add_test(NAME app.ui-windows-simulate-optimize-infill
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-optimize-infill-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-optimize-infill"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-optimize-infill PROPERTIES TIMEOUT 900)
