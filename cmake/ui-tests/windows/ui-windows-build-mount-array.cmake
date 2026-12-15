# SPDX-License-Identifier: MIT
# A mount copied with an array from the UI (mitcad#4606): Mount Component's
# Count and Spacing and the set's edit, a Rectangular Pattern of a mount
# picked by its timeline cell, a copy that lands on no side refused. The
# shared steps tools/ui-scripts/build-mount-array.mitcad-ui.
add_test(NAME app.ui-windows-build-mount-array
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-build-mount-array-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-build-mount-array"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-build-mount-array PROPERTIES TIMEOUT 360)
