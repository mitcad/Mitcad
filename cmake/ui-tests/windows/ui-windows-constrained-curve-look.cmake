# SPDX-License-Identifier: MIT
# The fully constrained curves' custom style (mitcad#3201): Preferences ›
# Sketch's color and line width drawn without outlines, finished, edited
# and through the bodies, at ratio 1 and 1.25; the Linux test's shared
# input script (tools/ui-constrained-curve-look-test.sh).
add_test(NAME app.ui-windows-constrained-curve-look
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-constrained-curve-look-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-constrained-curve-look"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-constrained-curve-look PROPERTIES TIMEOUT 600)
