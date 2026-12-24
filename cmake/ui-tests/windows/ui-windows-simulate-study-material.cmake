# SPDX-License-Identifier: MIT
# Study Material's body's own material and a study's override (mitcad#5925):
# the shared steps of tools/ui-scripts/simulate-study-material.mitcad-ui in
# the Floating and the Docked layout (tools/ui-simulate-study-material-test.sh).
add_test(NAME app.ui-windows-simulate-study-material
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-study-material-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-study-material"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-study-material PROPERTIES TIMEOUT 600)
