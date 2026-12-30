# SPDX-License-Identifier: MIT
# What a wing has round its ribs and spars and the list of its parts
# (mitcad#7785): made in the Floating layout, stored ones edited in the Docked
# layout; the shared steps of tools/ui-wing-production-test.sh.
add_test(NAME app.ui-windows-wing-production
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wing-production-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-wing-production"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-wing-production PROPERTIES TIMEOUT 280)
