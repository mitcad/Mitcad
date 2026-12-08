# SPDX-License-Identifier: MIT
# Move/Copy's point picks in close-up (mitcad#3544, mitcad#3738): the Linux
# test's shared input scripts (tools/ui-move-point-close-up-test.sh) in the
# Floating and the Docked layout, and the cue and the close-up on a light
# and a dark view at device pixel ratio 1 and 1.25, their pictures kept.
add_test(NAME app.ui-windows-move-point-close-up
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-move-point-close-up-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-move-point-close-up"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-move-point-close-up PROPERTIES TIMEOUT 900)
