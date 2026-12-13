# SPDX-License-Identifier: MIT
# The sketch Point tool shows the point a click would place under the
# pointer before the click (mitcad#4539): the Linux test's shared input
# script (tools/ui-sketch-point-preview-test.sh).
add_test(NAME app.ui-windows-sketch-point-preview
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-point-preview-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-point-preview"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-point-preview PROPERTIES TIMEOUT 360)
