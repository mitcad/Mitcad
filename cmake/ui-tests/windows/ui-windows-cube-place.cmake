# SPDX-License-Identifier: MIT
# The orientation cube moved anywhere in the 3D view (mitcad#3347, GitHub
# mitcad/Mitcad#1117): by its handle and with Space held, snapped to the
# view's edges, clamped and moved off cards, Compact view only at the
# default place, Reset Cube Position, the place kept after a restart,
# Floating and Docked; the handle from the keyboard, Esc during a drag and
# Space beside other focused controls (mitcad#3453). The Linux test's
# shared input scripts (tools/ui-cube-place-test.sh).
add_test(NAME app.ui-windows-cube-place
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-cube-place-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-cube-place"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-cube-place PROPERTIES TIMEOUT 600)
