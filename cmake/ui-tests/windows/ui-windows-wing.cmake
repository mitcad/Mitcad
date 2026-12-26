# SPDX-License-Identifier: MIT
# Wing (mitcad#6185) on Mesa's software renderer: previewed and canceled,
# made from user parameters, edited and followed by its root chord, in the
# Floating and the Docked layout; the shared steps of tools/ui-wing-test.sh.
add_test(NAME app.ui-windows-wing
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wing-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wing"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wing PROPERTIES TIMEOUT 100)
