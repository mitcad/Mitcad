# SPDX-License-Identifier: MIT
# The print patterns' icons in the settings form (mitcad#7112): a pattern
# chosen with its icon, Auto without one; the Linux test's shared input
# script.
add_test(NAME app.ui-windows-print-pattern-icons
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-print-pattern-icons-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-print-pattern-icons"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-print-pattern-icons PROPERTIES TIMEOUT 360)
