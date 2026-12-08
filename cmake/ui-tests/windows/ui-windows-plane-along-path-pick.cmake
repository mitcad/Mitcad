# SPDX-License-Identifier: MIT
# Plane Along Path with its Path picked in the view (mitcad#3700): two top
# edges of a block and two lines of a 2D sketch clicked in the view make one
# path each, marked at its ends; the plane saved on the two sketch curves
# opens for edit with them. The Linux test's shared input script
# (tools/ui-plane-along-path-pick-test.sh).
add_test(NAME app.ui-windows-plane-along-path-pick
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-plane-along-path-pick-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-plane-along-path-pick"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-plane-along-path-pick PROPERTIES TIMEOUT 360)
