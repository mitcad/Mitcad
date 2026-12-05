# SPDX-License-Identifier: MIT
# A sketch's origin chosen on its plane (mitcad#3445, follow-up of
# mitcad#3204): Create Sketch with a face and a corner or a circular edge
# selected, Create Sketch at Face Center from the face's context menu,
# Mirror and Circular Pattern about the chosen origin, and Redefine Sketch
# Plane's Face Center and Origin picks with their preview, in the Floating
# and the Docked layout; the Linux test's shared input script
# (tools/ui-sketch-origin-picks-test.sh).
add_test(NAME app.ui-windows-sketch-origin-picks
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-origin-picks-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-origin-picks"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-origin-picks PROPERTIES TIMEOUT 900)
