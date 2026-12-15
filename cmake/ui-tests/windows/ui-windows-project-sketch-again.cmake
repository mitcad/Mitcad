# SPDX-License-Identifier: MIT
# Project Sketch Again from the Timeline's and the Browser's menus
# (mitcad#4799): sketch mode opens on the sketch and the panel starts in it
# with the curves added; OK, one Undo, Cancel, and a later sketch refused
# as the replacement, Floating and Docked. The Linux test's shared input
# script (tools/ui-project-sketch-again-test.sh).
add_test(NAME app.ui-windows-project-sketch-again
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-project-sketch-again-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-project-sketch-again"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-project-sketch-again PROPERTIES TIMEOUT 720)
