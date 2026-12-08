# SPDX-License-Identifier: MIT
# Saved Positions of an assembly (mitcad#3705, follow-up of mitcad#3395):
# the Browser's Positions folder (rename, delete and Undo, a double-click
# shows one, Capture Position from its menu), Projection Position from a
# projected line's context menu, Project's Position chooser and Show
# Position's panel, Floating and Docked. The Linux test is
# tools/ui-assembly-positions-test.sh.
add_test(NAME app.ui-windows-assembly-positions
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-assembly-positions-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-assembly-positions" -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-assembly-positions PROPERTIES TIMEOUT 840)
