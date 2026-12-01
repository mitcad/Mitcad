# SPDX-License-Identifier: MIT
# The Make card's Lay Flat (mitcad#2910), the Linux test's shared input
# script: with a face of a box selected, the card's Lay Flat sets it as the
# body's print orientation, which the design saved keeps.
add_test(NAME app.ui-windows-make-card-lay-flat
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-make-card-lay-flat-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-make-card-lay-flat"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-make-card-lay-flat PROPERTIES TIMEOUT 300)
