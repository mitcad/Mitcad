# SPDX-License-Identifier: MIT
# Mount Component's tools (mitcad#4374): Source From Library..., Bring the
# Holes Along from the Browser and the timeline, and Mount Setup after
# Replace Component. The Linux test's shared input script
# (tools/ui-build-mount-tools-test.sh).
add_test(NAME app.ui-windows-build-mount-tools
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-tools-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-tools"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-tools PROPERTIES TIMEOUT 420)
