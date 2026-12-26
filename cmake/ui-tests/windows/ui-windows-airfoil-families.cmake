# SPDX-License-Identifier: MIT
# The NACA families in the airfoil rows (mitcad#6187) on Mesa's software
# renderer: a sketch's airfoil and a wing's ends made other families', in the
# Floating and the Docked layout; the shared steps of
# tools/ui-airfoil-families-test.sh.
add_test(NAME app.ui-windows-airfoil-families
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-airfoil-families-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-airfoil-families"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-airfoil-families PROPERTIES TIMEOUT 100)
