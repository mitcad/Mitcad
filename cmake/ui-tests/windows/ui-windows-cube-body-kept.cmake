# SPDX-License-Identifier: MIT
# The body in the orientation cube's place in its appearance colours, kept
# for every design and over restarts until Restore Orientation Cube
# (mitcad#6379): the shared steps of tools/ui-cube-body-kept-test.sh in three
# runs of the application, the second one Docked.
add_test(NAME app.ui-windows-cube-body-kept
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-body-kept-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-body-kept"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-body-kept PROPERTIES TIMEOUT 600)
