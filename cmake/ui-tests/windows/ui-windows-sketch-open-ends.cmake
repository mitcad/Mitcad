# SPDX-License-Identifier: MIT
# The Sketch Palette's Show Open Ends (mitcad#5753, mitcad#5875): the marks
# and the count through edits, Undo and Redo, then its row whole in a
# 1024 x 768 window. The Linux test's shared input scripts
# (tools/ui-sketch-open-ends-test.sh), in the Floating and the Docked
# layout.
add_test(NAME app.ui-windows-sketch-open-ends
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-open-ends-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-open-ends"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-open-ends PROPERTIES TIMEOUT 1260)
