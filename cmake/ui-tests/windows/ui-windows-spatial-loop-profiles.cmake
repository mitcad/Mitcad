# SPDX-License-Identifier: MIT
# Closed flat loops of a 3D sketch out of its sketch plane as profiles of
# Extrude, Revolve, Sweep and Loft (mitcad#7383), Floating and Docked. The
# Linux test's shared input script (tools/ui-spatial-loop-profiles-test.sh).
add_test(NAME app.ui-windows-spatial-loop-profiles
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-spatial-loop-profiles-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-spatial-loop-profiles"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-spatial-loop-profiles PROPERTIES TIMEOUT 1200)
