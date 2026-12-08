# SPDX-License-Identifier: MIT
# The Sketch Palette's checked buttons (mitcad#3709): a family's variant,
# single buttons and a constraint drawn with their icons inside the accent
# outline, never filled, in the Docked and the Floating layout, light and
# dark, with Windows 11's own style. The Linux test's shared input script
# (tools/ui-sketch-palette-checked-look-test.sh).
add_test(NAME app.ui-windows-sketch-palette-checked-look
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-palette-checked-look-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-palette-checked-look"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-palette-checked-look PROPERTIES TIMEOUT 600)
