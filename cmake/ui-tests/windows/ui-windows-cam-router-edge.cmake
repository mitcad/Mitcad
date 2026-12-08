# SPDX-License-Identifier: MIT
# Router Edge Milling (mitcad#2604, mitcad#3737): two Router Edges milled
# with the bits the model takes from the library, generated, one edited.
# The Linux test's shared input script (tools/ui-cam-router-edge-test.sh,
# tools/ui-scripts/cam-router-edge.mitcad-ui), run by
# tools/ui-windows-wood-test.ps1.
add_test(NAME app.ui-windows-cam-router-edge
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-wood-test.ps1" -Name cam-router-edge
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cam-router-edge"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cam-router-edge PROPERTIES TIMEOUT 600)
