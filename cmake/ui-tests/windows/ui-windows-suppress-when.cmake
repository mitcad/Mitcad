# SPDX-License-Identifier: MIT
# Suppress When on a linked design's feature (mitcad#7370): the condition is
# kept while it does not hold, followed when the option switches, and there
# after a save and open; the Linux test's shared input scripts.
add_test(NAME app.ui-windows-suppress-when
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-suppress-when-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-suppress-when"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-suppress-when PROPERTIES TIMEOUT 300)
