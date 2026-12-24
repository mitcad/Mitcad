# SPDX-License-Identifier: MIT
# Elastic Support, Point Mass, a pressure's liquid and a load's area
# (mitcad#6151): the shared steps of
# tools/ui-scripts/simulate-conditions.mitcad-ui in the Floating and the
# Docked layout (tools/ui-simulate-conditions-test.sh).
add_test(NAME app.ui-windows-simulate-conditions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-conditions-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-conditions"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-conditions PROPERTIES TIMEOUT 600)
