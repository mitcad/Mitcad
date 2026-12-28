# SPDX-License-Identifier: MIT
# The CNC Libraries window (mitcad#7226): its six tabs by place, a design's
# tool marked and given back, items copied to the project; the Linux
# test's shared input script (tools/ui-scripts/cam-libraries.mitcad-ui).
add_test(NAME app.ui-windows-cam-libraries
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cam-libraries-test.ps1" -Name cam-libraries
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-libraries"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-libraries PROPERTIES TIMEOUT 360)
