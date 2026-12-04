# SPDX-License-Identifier: MIT
# Check Geometry (mitcad#3113): a surface body's opening found, painted and
# framed from its result row, nothing kept, the opening patched, the closed
# box clean. The Linux test's shared input script
# (tools/ui-check-geometry-test.sh).
add_test(NAME app.ui-windows-check-geometry
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-check-geometry-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-check-geometry"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-check-geometry PROPERTIES TIMEOUT 360)
