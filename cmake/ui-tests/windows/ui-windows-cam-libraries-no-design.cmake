# SPDX-License-Identifier: MIT
# The CNC Libraries window without a design (mitcad#7226): My library and
# Built-in in every tab; the Linux
# test's shared input script (tools/ui-scripts/cam-libraries-no-design.mitcad-ui).
add_test(NAME app.ui-windows-cam-libraries-no-design
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-libraries-test.ps1" -Name cam-libraries-no-design
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-libraries-no-design"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-libraries-no-design PROPERTIES TIMEOUT 360)
