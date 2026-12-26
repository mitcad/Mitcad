# SPDX-License-Identifier: MIT
# Airfoil and Edit Airfoil (mitcad#6184), Floating and Docked: a section of
# named values made, followed, reopened and edited. The Linux test's shared
# input script (tools/ui-sketch-airfoil-test.sh).
add_test(NAME app.ui-windows-sketch-airfoil
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-airfoil-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-airfoil"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-airfoil PROPERTIES TIMEOUT 420)
