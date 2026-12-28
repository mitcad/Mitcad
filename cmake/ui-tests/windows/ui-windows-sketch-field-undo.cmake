# SPDX-License-Identifier: MIT
# Undo and Redo by their keys while a drawing tool's value field has the
# keyboard and nothing is typed into it (mitcad#7294, GitHub
# mitcad/Mitcad#2015). The Linux test's shared input script
# (tools/ui-sketch-field-undo-test.sh).
add_test(NAME app.ui-windows-sketch-field-undo
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-field-undo-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-field-undo"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-field-undo PROPERTIES TIMEOUT 180)
