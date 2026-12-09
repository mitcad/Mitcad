# SPDX-License-Identifier: MIT
# Acknowledge Warning in the Sketch Palette (mitcad#3956): in Edit Sketch a
# sketch's warning acknowledged and shown again from the palette, with
# Undo, Redo and Cancel Sketch; the Linux test's shared input script.
add_test(NAME app.ui-windows-sketch-acknowledge-warning
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-acknowledge-warning-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-acknowledge-warning"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-acknowledge-warning PROPERTIES TIMEOUT 300)
