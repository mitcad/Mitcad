# SPDX-License-Identifier: MIT
# The selection card shows the distance and angle between two selected items
# (mitcad#6968), in the Floating and the Docked layout; the same shared
# script as Linux.
add_test(NAME app.ui-windows-selection-pair
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-selection-pair-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-selection-pair"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-selection-pair PROPERTIES TIMEOUT 300)
