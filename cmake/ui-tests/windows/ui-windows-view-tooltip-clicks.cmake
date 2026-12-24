# SPDX-License-Identifier: MIT
# One click on the geometry under each tooltip of the 3D view (mitcad#4105):
# the Linux test's shared input script (tools/ui-view-tooltip-clicks-test.sh,
# tools/ui-scripts/view-tooltip-clicks.mitcad-ui), the press's way decided
# by the system's own hit test, in session 0 by the windows' order and
# styles.
add_test(NAME app.ui-windows-view-tooltip-clicks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-view-tooltip-clicks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-view-tooltip-clicks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-view-tooltip-clicks PROPERTIES TIMEOUT 300)
