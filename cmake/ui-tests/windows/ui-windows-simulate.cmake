# SPDX-License-Identifier: MIT
# The Simulate workspace (mitcad#1335, mitcad#3283): the shared steps of
# tools/ui-scripts/simulate.mitcad-ui, a study made, set up, checked and
# solved, its results and Browser rows read (tools/ui-simulate-test.sh).
add_test(NAME app.ui-windows-simulate
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-simulate-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-simulate"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-simulate PROPERTIES TIMEOUT 600)
