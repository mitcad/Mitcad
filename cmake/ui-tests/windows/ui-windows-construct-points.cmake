# SPDX-License-Identifier: MIT
# Point Offset from Plane or Face and Points from Coordinates (mitcad#3999):
# the base on an origin plane, a construction plane, a planar and a curved
# face with Offset 0 and either sign, rows in the component's frame and a
# turned Coordinate System as one undo step, Cancel and an invalid row
# adding nothing, and a 3D sketch line linked to construction points by
# picking them. The Linux test's shared input script
# (tools/ui-construct-points-test.sh).
add_test(NAME app.ui-windows-construct-points
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-construct-points-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-construct-points"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-construct-points PROPERTIES TIMEOUT 600)
