# SPDX-License-Identifier: MIT
# The selection button that takes the picks says Selecting… (mitcad#3541):
# Blend Curve's and Circular Pattern's selection inputs, one checked and
# saying Selecting…, the others their own text, counts kept, the panel's
# inputs whole, Floating and Docked, light and dark, at 100 % and 175 %.
# The Linux test's shared input script (tools/ui-selecting-caption-test.sh).
add_test(NAME app.ui-windows-selecting-caption
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-selecting-caption-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-selecting-caption"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-selecting-caption PROPERTIES TIMEOUT 600)
