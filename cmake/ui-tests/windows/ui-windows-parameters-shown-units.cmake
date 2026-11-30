# SPDX-License-Identifier: MIT
# Edit Parameters' Expression and Value cells without the unit the Unit
# column says (mitcad#2672): a saved bare 10 and a saved 10 mm both show
# 10; 1 in keeps its unit; Edit Formula… and the cell's editor hold the
# expression as saved. The Linux test's shared input script
# (tools/ui-parameters-shown-units-test.sh).
add_test(NAME app.ui-windows-parameters-shown-units
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-parameters-shown-units-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-parameters-shown-units"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-parameters-shown-units PROPERTIES TIMEOUT 300)
