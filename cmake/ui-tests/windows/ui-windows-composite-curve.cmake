# SPDX-License-Identifier: MIT
# Composite Curve (mitcad#3905, of mitcad#3866): two boxes' edges picked
# into one chain with the preview's length, OK, and one open edge of a
# surface that follows its sketch, Floating and Docked. The Linux test's
# shared input script (tools/ui-composite-curve-test.sh).
add_test(NAME app.ui-windows-composite-curve
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-composite-curve-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-composite-curve"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-composite-curve PROPERTIES TIMEOUT 600)
