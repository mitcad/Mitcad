# SPDX-License-Identifier: MIT
# Tolerance Stack (mitcad#7237): the user guide's shaft and housing from the
# picks of the gap to its result by each method; the table as CSV and
# printed; kept as ToleranceStack1, duplicated, a closer tolerance, saved.
# The Linux test's shared input script (tools/ui-tolerance-stack-test.sh).
add_test(NAME app.ui-windows-tolerance-stack
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-tolerance-stack-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-tolerance-stack"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-tolerance-stack PROPERTIES TIMEOUT 360)
