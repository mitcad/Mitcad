# SPDX-License-Identifier: MIT
# The studies' Show eyes and the results that follow the current study
# (mitcad#5924): the shared steps of
# tools/ui-scripts/simulate-result-eyes.mitcad-ui in the Floating and the
# Docked layout (tools/ui-simulate-result-eyes-test.sh).
add_test(NAME app.ui-windows-simulate-result-eyes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-result-eyes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate-result-eyes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate-result-eyes PROPERTIES TIMEOUT 900)
