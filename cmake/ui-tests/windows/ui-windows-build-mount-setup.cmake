# SPDX-License-Identifier: MIT
# Mount Component of a component without its mount setup (mitcad#4533): a
# plate with four holes picked by its face alone, previewed on a profile's
# side before its setup is made, set up and mounted by Mount, which closes
# the panel; its setup's frames hidden, one undo takes it back.
add_test(NAME app.ui-windows-build-mount-setup
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-setup-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-setup"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-setup PROPERTIES TIMEOUT 300)
