# SPDX-License-Identifier: MIT
# Airfoils from files (mitcad#6186) on Mesa's software renderer: a sketch's
# airfoil and a wing's root from a coordinate file, replaced and refused, in
# the Floating and the Docked layout; the shared steps of
# tools/ui-airfoil-file-test.sh.
add_test(NAME app.ui-windows-airfoil-file
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-airfoil-file-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-airfoil-file"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-airfoil-file PROPERTIES TIMEOUT 100)
