# SPDX-License-Identifier: MIT
# A plane chosen from the pick list while Create Sketch and Create 3D
# Sketch wait for one (mitcad#3340): the listed plane behind a face, opaque
# or Transparent, starts one sketch on it, the face's row one on the face,
# in the Floating and the Docked layout; the Linux test's shared input
# script (tools/ui-pick-list-sketch-plane-test.sh).
add_test(NAME app.ui-windows-pick-list-sketch-plane
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-pick-list-sketch-plane-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-pick-list-sketch-plane"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-pick-list-sketch-plane PROPERTIES TIMEOUT 600)
