# SPDX-License-Identifier: MIT
# Project applies each pick at once, and Projection Link (mitcad#3836,
# mitcad#3929): the Linux test's shared input script
# (tools/ui-sketch-project-picks-test.sh), Floating and Docked.
add_test(NAME app.ui-windows-sketch-project-picks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-project-picks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-project-picks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-project-picks PROPERTIES TIMEOUT 600)
