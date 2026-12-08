# SPDX-License-Identifier: MIT
# A Build panel's grain in the view, turned (mitcad#2604, mitcad#3737): the
# plywood sheet's texture laid along its width, then along its height. The
# Linux test's shared input script (tools/ui-panel-grain-view-test.sh,
# tools/ui-scripts/panel-grain-view.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-panel-grain-view
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name panel-grain-view
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-panel-grain-view"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-panel-grain-view PROPERTIES TIMEOUT 600)
