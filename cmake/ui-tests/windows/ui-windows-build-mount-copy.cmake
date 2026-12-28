# SPDX-License-Identifier: MIT
# A reopened Mount Component copied to another profile with Shift + click
# on Mount (mitcad#7314): a bracket and a set of three with their screws,
# in the Docked and the Floating layout. The shared steps
# tools/ui-scripts/build-mount-copy.mitcad-ui.
add_test(NAME app.ui-windows-build-mount-copy
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-copy-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-copy"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-copy PROPERTIES TIMEOUT 540)
