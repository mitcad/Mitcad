# SPDX-License-Identifier: MIT
# Interference over a motion (mitcad#7238): a door that hits a pipe, from
# the pick of its joint to the collision's row, the preview and back, kept
# and run again. The Linux test's shared input scripts
# (tools/ui-interference-motion-test.sh).
add_test(NAME app.ui-windows-interference-motion
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-interference-motion-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-interference-motion"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-interference-motion PROPERTIES TIMEOUT 900)
