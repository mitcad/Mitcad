# SPDX-License-Identifier: MIT
# Sketch point markers (mitcad#1705, mitcad#1764; off by default since
# mitcad#3625): no sketch draws them by default, the 2D sketches' and the
# 3D sketch's hidden points still hover, drag, select and snap; the Sketch
# Palette's Show points draws them for the session; Preferences › Sketch ›
# Show sketch points turned on is the start state after a restart, and off
# again hides them at once. The Linux test's shared input scripts
# (tools/ui-sketch-show-points-test.sh).
add_test(NAME app.ui-windows-sketch-show-points
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-show-points-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-show-points"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-show-points PROPERTIES TIMEOUT 480)
