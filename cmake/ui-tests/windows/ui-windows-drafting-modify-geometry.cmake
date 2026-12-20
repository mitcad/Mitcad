# SPDX-License-Identifier: MIT
# 2D drafting modify commands on a drawing's sheet (mitcad#4742): Offset,
# Trim and Fillet, each object picked by a click on it, through the shared
# steps of tools/ui-scripts/drafting-modify-geometry.mitcad-ui.
add_test(NAME app.ui-windows-drafting-modify-geometry
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-drafting-modify-geometry-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-drafting-modify-geometry"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-drafting-modify-geometry PROPERTIES TIMEOUT 180)
