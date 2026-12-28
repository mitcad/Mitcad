# SPDX-License-Identifier: MIT
# Overlaps accepted in the Interference panel (mitcad#7242): a pin's press
# fit accepted with a note, told again as grown once it goes deeper, and no
# longer accepted when asked. The Linux test's shared input script
# (tools/ui-accepted-overlaps-test.sh).
add_test(NAME app.ui-windows-accepted-overlaps
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-accepted-overlaps-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-accepted-overlaps"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-accepted-overlaps PROPERTIES TIMEOUT 400)
