# SPDX-License-Identifier: MIT
# Sketch buttons on the Browser's feature rows (mitcad#3199): a button for
# each sketch on a folded feature row, the list's button on a narrow row,
# a double-click or (by the preference) a click opening the sketch, a right
# click its menu, Alt+Down the list. The Linux test's shared input script
# (tools/ui-browser-sketch-buttons-test.sh).
add_test(NAME app.ui-windows-browser-sketch-buttons
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-browser-sketch-buttons-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-browser-sketch-buttons"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-browser-sketch-buttons PROPERTIES TIMEOUT 360)
