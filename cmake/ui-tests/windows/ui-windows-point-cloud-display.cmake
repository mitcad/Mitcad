# SPDX-License-Identifier: MIT
# Point Cloud Display (mitcad#3533): the shared steps of
# tools/ui-scripts/point-cloud-display.mitcad-ui, a cloud's look and its
# clip by a box, a face, an origin plane, an inclined plane and a placed
# component's sketch plane, turned off and on from the Browser
# (tools/ui-point-cloud-display-test.sh).
add_test(NAME app.ui-windows-point-cloud-display
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-point-cloud-display-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-point-cloud-display"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-point-cloud-display PROPERTIES TIMEOUT 900)
