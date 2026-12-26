# SPDX-License-Identifier: MIT
# Surface Extrude's Taper Angle and Taper Angle 2 (mitcad#6980): a profile
# and an open curve extruded with a taper typed in the panel, and shown
# again when edited. The Linux test's shared input script
# (tools/ui-surface-extrude-taper-test.sh).
add_test(NAME app.ui-windows-surface-extrude-taper
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-surface-extrude-taper-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-surface-extrude-taper"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-surface-extrude-taper PROPERTIES TIMEOUT 240)
