# SPDX-License-Identifier: MIT
# View › Turntable (mitcad#3249): the Linux test's shared input script
# (tools/ui-view-turntable-test.sh, tools/ui-scripts/view-turntable.mitcad-ui)
# in the Floating and the Docked layout: pinned to the navigation bar after
# Edit Parameters, started and stopped from it, the camera turned about the
# design's Z axis with its tilt and zoom kept, the speed preference applied
# at once, the design unchanged, and the wheel, an arrow key and Fit
# stopping it.
add_test(NAME app.ui-windows-view-turntable
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-turntable-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-view-turntable"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-turntable PROPERTIES TIMEOUT 420)
