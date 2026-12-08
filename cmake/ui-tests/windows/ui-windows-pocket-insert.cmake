# SPDX-License-Identifier: MIT
# Pocket Insert (mitcad#3672) through the shared Qt panel test script.
add_test(NAME app.ui-windows-pocket-insert
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-pocket-insert-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-pocket-insert"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-pocket-insert PROPERTIES TIMEOUT 300)
