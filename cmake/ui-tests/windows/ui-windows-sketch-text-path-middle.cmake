# SPDX-License-Identifier: MIT
# A sketch text centered on a path (mitcad#5231): a line picked in Edit
# Text's Path, Vertical Alignment Middle, OK, and Edit Text opened again
# shows Middle; the saved text is centered on the line and follows it.
# The Linux test's shared input script (tools/ui-sketch-text-path-middle-test.sh).
add_test(NAME app.ui-windows-sketch-text-path-middle
  COMMAND powershell -NoProfile -ExecutionPolicy Bypass
          -File "${CMAKE_SOURCE_DIR}/tools/ui-windows-sketch-text-path-middle-test.ps1"
          -App "$<TARGET_FILE:mitcad>" -Cli "$<TARGET_FILE:mitcad-cli>"
          -Out "${CMAKE_BINARY_DIR}/ui-windows-sketch-text-path-middle"
          -QtBin "$<TARGET_FILE_DIR:Qt6::Core>")
set_tests_properties(app.ui-windows-sketch-text-path-middle PROPERTIES TIMEOUT 300)
