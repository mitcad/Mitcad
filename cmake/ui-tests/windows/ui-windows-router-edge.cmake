# SPDX-License-Identifier: MIT
# Router Edge (mitcad#2604, mitcad#3737): the demo block's top front edge
# bevelled by a chamfer bit, RouterEdge1 in the timeline. The Linux test's
# shared input script (tools/ui-router-edge-test.sh,
# tools/ui-scripts/router-edge.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-router-edge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name router-edge
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-router-edge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-router-edge PROPERTIES TIMEOUT 600)
