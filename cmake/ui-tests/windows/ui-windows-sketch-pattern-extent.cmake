# SPDX-License-Identifier: MIT
# The sketch Rectangular Pattern's Distance Type (mitcad#3957): a circle's
# copies spread over an Extent, then as many as Fit to Extent holds with a
# Minimum Gap, kept by Edit Pattern, in the Floating and the Docked layout.
# The Linux test's shared input script (tools/ui-sketch-pattern-extent-test.sh).
add_test(NAME app.ui-windows-sketch-pattern-extent
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-pattern-extent-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-pattern-extent"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-pattern-extent PROPERTIES TIMEOUT 660)
