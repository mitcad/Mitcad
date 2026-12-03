# SPDX-License-Identifier: MIT
# One Open and one Save As with their places (mitcad#2628): Open... from
# This computer through the file dialog, from Projects and with
# Read-only; Save As... into a project. The Linux test's shared input
# script (tools/ui-open-save-places-test.sh).
add_test(NAME app.ui-windows-open-save-places
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-open-save-places-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-open-save-places"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-open-save-places PROPERTIES TIMEOUT 300)
