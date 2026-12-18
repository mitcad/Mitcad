# SPDX-License-Identifier: MIT
# Project's double-click on another sketch's curve projects its closed
# loop, else its open chain, as one undo step; Project with Options… takes
# the loop into Geometry (mitcad#5278). The Linux test's shared input
# script (tools/ui-sketch-project-double-click-test.sh).
add_test(NAME app.ui-windows-sketch-project-double-click
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-project-double-click-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-project-double-click"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-project-double-click PROPERTIES TIMEOUT 200)
