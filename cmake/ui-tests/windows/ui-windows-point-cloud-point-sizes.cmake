# SPDX-License-Identifier: MIT
# A point cloud's point sizes in the framebuffer (mitcad#3761): the shared
# steps of tools/ui-scripts/point-cloud-point-sizes.mitcad-ui at device
# pixel ratio 1 and 2, the renderer given 1, 0.5 and 2 framebuffer pixels;
# a 1-pixel point lights a device pixel, the rest is a record with the
# view's frames (tools/ui-point-cloud-point-sizes-test.sh).
add_test(NAME app.ui-windows-point-cloud-point-sizes
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-point-cloud-point-sizes-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-point-cloud-point-sizes"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-point-cloud-point-sizes PROPERTIES TIMEOUT 900)
