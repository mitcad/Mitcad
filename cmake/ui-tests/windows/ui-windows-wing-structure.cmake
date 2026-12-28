# SPDX-License-Identifier: MIT
# A wing's ribs and spars (mitcad#7196): a structure built in the Floating
# layout, a stored one edited in the Docked layout; the shared steps of
# tools/ui-wing-structure-test.sh.
add_test(NAME app.ui-windows-wing-structure
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wing-structure-test.ps1"
          -App "$<TARGET_FILE:mitcad>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wing-structure"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wing-structure PROPERTIES TIMEOUT 100)
