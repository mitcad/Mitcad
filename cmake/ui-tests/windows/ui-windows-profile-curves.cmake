# SPDX-License-Identifier: MIT
# Profiles of curves of several sketches in Extrude, Revolve, Sweep and
# Loft, and Boundary Surface's Portions to Keep on a chord across a circle
# (mitcad#3447), Floating and Docked. The Linux test's shared input script
# (tools/ui-profile-curves-test.sh).
add_test(NAME app.ui-windows-profile-curves
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-profile-curves-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-profile-curves"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-profile-curves PROPERTIES TIMEOUT 1200)
