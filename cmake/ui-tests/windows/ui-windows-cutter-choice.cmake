# SPDX-License-Identifier: MIT
# The Tool choice in Dogbone and Kerf Cuts (mitcad#7226), and what a changed
# library tool does to a feature made with it; the Linux
# test's shared input script (tools/ui-scripts/cutter-choice.mitcad-ui).
add_test(NAME app.ui-windows-cutter-choice
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-libraries-test.ps1" -Name cutter-choice
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cutter-choice"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cutter-choice PROPERTIES TIMEOUT 360)
