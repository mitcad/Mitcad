# SPDX-License-Identifier: MIT
# A click on a dimension of the edited sketch puts its parameter's name into
# the value field of a sketch command's panel that has the keyboard
# (mitcad#5999): Rectangular Pattern's and Edit Pattern's Spacing, in the
# Floating and the Docked layout. The Linux test's shared input script
# (tools/ui-sketch-dimension-insert-test.sh).
add_test(NAME app.ui-windows-sketch-dimension-insert
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-dimension-insert-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-dimension-insert"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-dimension-insert PROPERTIES TIMEOUT 660)
