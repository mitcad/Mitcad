# SPDX-License-Identifier: MIT
# Mount Component (mitcad#4345, mitcad#4374): a bracket with its mount
# setup mounted on a profile's side, four drilled holes cut into the
# profile, one undo takes it back. The Linux test's shared input script
# (tools/ui-build-mount-test.sh).
add_test(NAME app.ui-windows-build-mount
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount PROPERTIES TIMEOUT 300)
