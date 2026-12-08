# SPDX-License-Identifier: MIT
# Thin Extrude of body geometry (mitcad#3535): a top face carried into Thin
# Extrude and joined walls around it, then two edges of another block's top
# with the distance arrow and the wall along them. The Linux test's shared
# input script (tools/ui-extrude-thin-body-geometry-test.sh).
add_test(NAME app.ui-windows-extrude-thin-body-geometry
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-extrude-thin-body-geometry-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-extrude-thin-body-geometry"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-extrude-thin-body-geometry PROPERTIES TIMEOUT 300)
