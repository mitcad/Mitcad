# SPDX-License-Identifier: MIT
# A line's and an arc's midpoint picked in Coincident and
# Horizontal/Vertical (mitcad#3356): the Linux test's shared input script
# (tools/ui-sketch-midpoint-picks-test.sh).
add_test(NAME app.ui-windows-sketch-midpoint-picks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-midpoint-picks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-midpoint-picks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-midpoint-picks PROPERTIES TIMEOUT 360)
